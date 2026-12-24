"use strict";
(() => {
  const encoder = new TextEncoder(), decoder = new TextDecoder();
  let current = null;
  let pasted = new URLSearchParams(location.search).get("room") || "";
  document.addEventListener("paste", event => {
    pasted = (event.clipboardData?.getData("text") || "").slice(0, 512);
  });
  const text = (pointer, length) => decoder.decode(new Uint8Array(wasm_memory.buffer, pointer, length));
  let pendingStatus, status;
  const statusKey = "creatorFighterOnline";
  function readStatus() {
    if (pendingStatus !== undefined) {
      status = JSON.parse(pendingStatus);
      pendingStatus = undefined;
    }
    return status;
  }
  function replaceStatus(value) {
    status = value;
    pendingStatus = undefined;
  }
  if (!Object.hasOwn(window, statusKey)) {
    Object.defineProperty(window, statusKey, {
      configurable: true, enumerable: true, get: readStatus, set: replaceStatus,
    });
  }
  const close = () => {
    if (!current) return;
    const previous = current;
    current = null;
    previous.closed = true;
    clearTimeout(previous.deadline);
    previous.peer?.close();
    previous.socket?.close();
  };
  function start(room, build, rules) {
    close();
    const session = { queue: [], pendingInput: null, terminal: null, peer: null, socket: null, channels: [], closed: false, complete: false, finishing: false };
    current = session;
    function push(event) {
      if (session.closed || current !== session) return;
      if (event.type === "packet" && !event.control) {
        session.pendingInput = event;
        return;
      }
      if (session.queue.length >= 64) {
        session.terminal = { type: "error", message: "Reliable network event queue full" };
        session.pendingInput = null;
        session.closed = true;
        session.peer?.close(); session.socket?.close();
      } else session.queue.push(event);
    }
    function fail(message) {
      if (session.closed) return;
      push({ type: "error", message });
      session.pendingInput = null;
      session.closed = true;
      clearTimeout(session.deadline);
      session.peer?.close(); session.socket?.close();
    }
    function send(message) {
      if (session.socket.readyState !== WebSocket.OPEN) throw new Error("Lobby disconnected");
      session.socket.send(JSON.stringify(message));
    }
    const gathered = peer => new Promise((resolve, reject) => {
      if (peer.iceGatheringState === "complete") return resolve();
      const timeout = setTimeout(() => { cleanup(); reject(new Error("Connection discovery timed out")); }, 12000);
      const change = () => { if (peer.iceGatheringState === "complete") { cleanup(); resolve(); } };
      function cleanup() { clearTimeout(timeout); peer.removeEventListener("icegatheringstatechange", change); }
      peer.addEventListener("icegatheringstatechange", change);
    });
    function setup(welcome) {
      if (welcome.version !== 2 || !/^[a-f0-9]{24}$/.test(welcome.room)
          || !Number.isInteger(welcome.remaining_secs) || welcome.remaining_secs < 1 || welcome.remaining_secs > 1200
          || !["host", "guest"].includes(welcome.role) || !Array.isArray(welcome.ice_servers)
          || welcome.ice_servers.length > 4 || welcome.relay_allowed) throw new Error("Invalid lobby response");
      const iceServers = welcome.ice_servers.map(server => {
        if (!Array.isArray(server.urls) || server.urls.length > 4
            || server.urls.some(url => typeof url !== "string" || !url.startsWith("stun:"))) throw new Error("Invalid connection discovery server");
        return { urls: server.urls };
      });
      session.role = welcome.role;
      push({ type: "room", room: welcome.room, player: welcome.role === "host" ? 0 : 1, remaining_secs: welcome.remaining_secs });
      clearTimeout(session.deadline);
      session.deadline = setTimeout(() => fail("Invite expired. Create a new room."), welcome.remaining_secs * 1000 + 1000);
      const peer = session.peer = new RTCPeerConnection({ iceServers });
      peer.onconnectionstatechange = () => {
        if (["failed", "closed"].includes(peer.connectionState)) fail("Direct connection failed. Try another network.");
      };
      for (const [id, label, options] of [
        [0, "creator-fighter-control", { ordered: true }],
        [1, "creator-fighter-input", { ordered: false, maxRetransmits: 0 }],
      ]) {
        const channel = peer.createDataChannel(label, { id, negotiated: true, protocol: "creator-fighter-netplay-v1", ...options });
        channel.binaryType = "arraybuffer";
        channel.onopen = () => {
          if (!session.finishing && session.channels.length === 2 && session.channels.every(c => c.readyState === "open")) {
            session.finishing = true;
            send({ type: "finish" });
          }
        };
        channel.onmessage = event => {
          const data = typeof event.data === "string" ? event.data : decoder.decode(event.data);
          if (encoder.encode(data).length > 1024) return fail("Peer packet too large");
          push({ type: "packet", control: id === 0, data });
        };
        channel.onclose = () => fail("Opponent disconnected");
        channel.onerror = () => fail("Peer connection failed");
        session.channels[id] = channel;
      }
    }
    async function handle(message) {
      if (session.closed) return;
      switch (message.type) {
        case "welcome": setup(message); break;
        case "extended":
          if (session.role !== "host" || !Number.isInteger(message.remaining_secs)
              || message.remaining_secs < 1 || message.remaining_secs > 1200) throw new Error("Invalid invite extension");
          clearTimeout(session.deadline);
          session.deadline = setTimeout(() => fail("Invite expired. Create a new room."), message.remaining_secs * 1000 + 1000);
          push({ type: "extended", remaining_secs: message.remaining_secs });
          break;
        case "peer_joined":
          if (session.role === "host") {
            await session.peer.setLocalDescription(await session.peer.createOffer());
            await gathered(session.peer);
            send({ type: "signal", signal: { type: "offer", sdp: session.peer.localDescription.sdp } });
          }
          break;
        case "signal": {
          const signal = message.signal;
          if (!signal || typeof signal.sdp !== "string" || signal.sdp.length > 32768) throw new Error("Invalid peer description");
          if (signal.type === "offer" && session.role === "guest") {
            await session.peer.setRemoteDescription({ type: "offer", sdp: signal.sdp });
            await session.peer.setLocalDescription(await session.peer.createAnswer());
            await gathered(session.peer);
            send({ type: "signal", signal: { type: "answer", sdp: session.peer.localDescription.sdp } });
          } else if (signal.type === "answer" && session.role === "host") {
            await session.peer.setRemoteDescription({ type: "answer", sdp: signal.sdp });
          } else throw new Error("Unexpected peer description");
          break;
        }
        case "complete":
          session.complete = true;
          clearTimeout(session.deadline);
          session.socket.close();
          push({ type: "connected" });
          break;
        case "peer_left": fail("Opponent left the room"); break;
        case "error": fail(message.code === "expired" ? "Invite expired. Create a new room." : message.code === "incompatible" ? "Game versions do not match" : `Room unavailable (${message.code})`); break;
        default: throw new Error("Unexpected lobby response");
      }
    }
    const url = window.creatorFighterLobbyUrl || `${location.protocol === "https:" ? "wss:" : "ws:"}//${location.host}/lobby`;
    session.socket = new WebSocket(url);
    session.socket.onopen = () => send({
      type: room ? "join" : "create", version: 2, access_token: "", ...(room ? { room } : {}),
      identity: { core: "creator-fighter", content_hash: build, compatibility_hash: rules, mode: "shared_console" },
    });
    let chain = Promise.resolve();
    session.socket.onmessage = event => {
      chain = chain.then(() => {
        if (typeof event.data !== "string" || event.data.length > 40960) throw new Error("Invalid lobby message");
        return handle(JSON.parse(event.data));
      }).catch(error => fail(error.message));
    };
    session.socket.onerror = () => fail("Lobby unavailable");
    session.socket.onclose = () => { if (!session.complete) fail("Lobby disconnected"); };
    session.deadline = setTimeout(() => fail("Direct connection timed out. Try another network."), 120000);
  }
  miniquad_add_plugin({
    name: "creator_fighter_netplay", version: 1,
    register_plugin(imports) {
      imports.env.cf_online_status = (pointer, length) => {
        const snapshot = text(pointer, length);
        // Browser observers can replace the accessor to capture every frame.
        const property = Object.getOwnPropertyDescriptor(window, statusKey);
        if (property?.get === readStatus && property.set === replaceStatus) pendingStatus = snapshot;
        else window[statusKey] = JSON.parse(snapshot);
      };
      imports.env.cf_net_start = (room, length, build, rules) => start(text(room, length), text(build, 64), text(rules, 64));
      imports.env.cf_net_close = close;
      imports.env.cf_net_extend = () => {
        if (current?.role === "host" && !current.complete && current.socket?.readyState === WebSocket.OPEN) {
          current.socket.send(JSON.stringify({ type: "extend" }));
        }
      };
      imports.env.cf_net_paste = () => {
        navigator.clipboard?.readText?.().then(value => { pasted = value.slice(0, 512); }).catch(() => {});
      };
      imports.env.cf_match_load = (pointer, capacity) => {
        try {
          const bytes = encoder.encode(localStorage.getItem("creator-fighter-core-match") || "");
          if (bytes.length > capacity) return 0;
          new Uint8Array(wasm_memory.buffer, pointer, bytes.length).set(bytes);
          return bytes.length;
        } catch { return 0; }
      };
      imports.env.cf_match_save = (pointer, length) => {
        try { localStorage.setItem("creator-fighter-core-match", text(pointer, length)); return 1; }
        catch { return 0; }
      };
      imports.env.cf_net_read = (pointer, capacity) => {
        const session = current;
        let event = session?.queue.shift();
        if (!event && session?.terminal) {
          event = session.terminal;
          session.terminal = null;
        }
        if (!event && session?.pendingInput) {
          event = session.pendingInput;
          session.pendingInput = null;
        }
        if (!event) return 0;
        const bytes = encoder.encode(JSON.stringify(event));
        if (bytes.length > capacity) return -1;
        new Uint8Array(wasm_memory.buffer, pointer, bytes.length).set(bytes);
        return bytes.length;
      };
      imports.env.cf_net_send = (control, pointer, length) => {
        const channel = current?.channels[control ? 0 : 1];
        if (!channel || channel.readyState !== "open" || length > 1024) return 0;
        if (channel.bufferedAmount > 16384) return control ? 0 : 1;
        channel.send(new Uint8Array(wasm_memory.buffer, pointer, length).slice());
        return 1;
      };
      imports.env.cf_net_invite = (pointer, capacity) => {
        const bytes = encoder.encode(pasted.slice(0, 512));
        pasted = "";
        if (bytes.length > capacity) return 0;
        new Uint8Array(wasm_memory.buffer, pointer, bytes.length).set(bytes);
        return bytes.length;
      };
      imports.env.cf_net_copy = (pointer, length) => { navigator.clipboard?.writeText(text(pointer, length)).catch(() => {}); };
    }
  });
})();
