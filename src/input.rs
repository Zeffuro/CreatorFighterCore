use crate::Input;

pub fn combined(a: Input, b: Input) -> Input {
    let input = Input {
        left: a.left || b.left,
        right: a.right || b.right,
        down: a.down || b.down,
        jump: a.jump || b.jump,
        light: a.light || b.light,
        heavy: a.heavy || b.heavy,
        special: a.special || b.special,
        kick: a.kick || b.kick,
        special2: a.special2 || b.special2,
        taunt: a.taunt || b.taunt,
        throw: a.throw || b.throw,
        guard: a.guard || b.guard,
    };
    input.normalized()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn opposite_directions_from_mixed_devices_are_neutral() {
        let input = combined(
            Input {
                left: true,
                ..Input::default()
            },
            Input {
                right: true,
                light: true,
                ..Input::default()
            },
        );
        assert!(!input.left && !input.right && input.light);
    }
}
