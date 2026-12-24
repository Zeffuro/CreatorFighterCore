#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PromptFamily {
    #[default]
    Generic,
    Xbox,
    PlayStation,
}

impl PromptFamily {
    #[cfg(any(not(target_arch = "wasm32"), test))]
    pub fn detect(name: &str) -> Self {
        let name = name.to_ascii_lowercase();
        if ["dualsense", "dualshock", "playstation", "054c", "sony"]
            .iter()
            .any(|part| name.contains(part))
        {
            Self::PlayStation
        } else if ["xbox", "xinput", "045e", "microsoft"]
            .iter()
            .any(|part| name.contains(part))
        {
            Self::Xbox
        } else {
            Self::Generic
        }
    }

    pub fn from_code(code: u32) -> Self {
        match code {
            1 => Self::Xbox,
            2 => Self::PlayStation,
            _ => Self::Generic,
        }
    }

    pub fn selected(self, preference: &str) -> Self {
        match preference {
            "xbox" => Self::Xbox,
            "playstation" => Self::PlayStation,
            "generic" => Self::Generic,
            _ => self,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_identifiable_families_are_detected_and_override_is_presentation_only() {
        for name in [
            "DualSense Wireless Controller",
            "054c-09cc-Wireless Controller",
            "Sony DualShock 4",
        ] {
            assert_eq!(PromptFamily::detect(name), PromptFamily::PlayStation);
        }
        for name in [
            "Xbox 360 Controller",
            "XInput STANDARD GAMEPAD",
            "045e-028e",
        ] {
            assert_eq!(PromptFamily::detect(name), PromptFamily::Xbox);
        }
        assert_eq!(
            PromptFamily::detect("Wireless Controller"),
            PromptFamily::Generic
        );
        assert_eq!(PromptFamily::detect("8BitDo"), PromptFamily::Generic);
        assert_eq!(
            PromptFamily::Generic.selected("playstation"),
            PromptFamily::PlayStation
        );
        assert_eq!(PromptFamily::Xbox.selected("auto"), PromptFamily::Xbox);
        assert_eq!(PromptFamily::from_code(99), PromptFamily::Generic);
    }
}
