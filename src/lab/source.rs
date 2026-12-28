//! Attribute only the four supported test controls to Windows raw input.
//! No identifier, path, input history or typed content is retained.
use winit::{
    event::{DeviceEvent, ElementState},
    keyboard::{KeyCode, PhysicalKey},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TestControl {
    F7,
    Side4,
    Side5,
    Middle,
}

impl TestControl {
    pub(crate) fn from_event(event: &DeviceEvent) -> Option<Self> {
        match event {
            DeviceEvent::Key(raw)
                if raw.physical_key == PhysicalKey::Code(KeyCode::F7)
                    && raw.state == ElementState::Released =>
            {
                Some(Self::F7)
            }
            // winit's Windows backend enumerates the five raw button flags from zero.
            DeviceEvent::Button {
                button,
                state: ElementState::Released,
            } => match button {
                2 => Some(Self::Middle),
                3 => Some(Self::Side4),
                4 => Some(Self::Side5),
                _ => None,
            },
            _ => None,
        }
    }

    pub(crate) fn identify(self, path: Option<&str>) -> Signal {
        let pid = path.and_then(product).filter(|pid| match self {
            Self::F7 => matches!(pid, 0x02a6 | 0x0290 | 0x0292),
            _ => matches!(pid, 0x007c | 0x007d),
        });
        Signal { control: self, pid }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Side4 => "Bouton 4",
            Self::Side5 => "Bouton 5",
            Self::Middle => "Clic molette",
            Self::F7 => "F7",
        }
    }
}

pub(crate) struct Signal {
    control: TestControl,
    pid: Option<u16>,
}

impl Signal {
    pub(super) fn label(&self) -> String {
        let name = match self.pid {
            Some(0x007d) => "DeathAdder V2 Pro · HyperSpeed",
            Some(0x007c) => "DeathAdder V2 Pro · USB",
            Some(pid) => rustsynapse::hardware::model_name(pid),
            None => "Source non identifiée",
        };
        format!(
            "Dernier signal Windows    ·    {name}    /    {}",
            self.control.label()
        )
    }
}

pub(crate) fn product(path: &str) -> Option<u16> {
    let (kind, rest) = path.split_once('#')?;
    if !(kind.eq_ignore_ascii_case(r"\\?\HID") || kind.eq_ignore_ascii_case("HID")) {
        return None;
    }
    let identity = rest.split('#').next()?.to_ascii_lowercase();
    let code = identity.strip_prefix("vid_1532&pid_")?.split('&').next()?;
    (code.len() == 4)
        .then(|| u16::from_str_radix(code, 16).ok())
        .flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_matching_test_source_receives_a_device_name() {
        let mouse = Some(r"\\?\HID#VID_1532&PID_007D&MI_00#EXAMPLE");
        let keyboard = Some(r"\\?\hid#vid_1532&pid_02a6&mi_04&col01#EXAMPLE");
        assert_eq!(TestControl::Side4.identify(mouse).pid, Some(0x007d));
        assert_eq!(TestControl::F7.identify(keyboard).pid, Some(0x02a6));
        assert_eq!(TestControl::F7.identify(mouse).pid, None);
        assert_eq!(TestControl::Middle.identify(keyboard).pid, None);
        assert_eq!(TestControl::Side5.identify(None).pid, None);
        for id in [
            "HID#VID_2525&PID_007D",
            "HID#VID_1532&PID_007D0",
            "HID#VID_1532&PID_007E",
            "KEYBOARD",
        ] {
            assert!(TestControl::Middle.identify(Some(id)).pid.is_none());
        }
        let shown = TestControl::Side4.identify(mouse).label();
        assert!(shown.contains("DeathAdder") && !shown.contains("EXAMPLE"));
    }

    #[test]
    fn only_button_releases_on_the_test_list_are_eligible() {
        let event = |button, state| DeviceEvent::Button { button, state };
        for id in 0..6 {
            assert_eq!(
                TestControl::from_event(&event(id, ElementState::Pressed)),
                None
            );
            assert_eq!(
                TestControl::from_event(&event(id, ElementState::Released)),
                match id {
                    2 => Some(TestControl::Middle),
                    3 => Some(TestControl::Side4),
                    4 => Some(TestControl::Side5),
                    _ => None,
                }
            );
        }
    }
}
