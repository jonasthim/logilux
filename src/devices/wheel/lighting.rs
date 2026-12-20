//! RS50 desktop LIGHTSYNC slot configuration exposed by the kernel driver.

use super::{
    BoundWheel, Error, File, LED_SLOT_ATTRIBUTE, LightingEffect, Result, Settings, WheelProfile,
    attribute, decimal, io, stale_wheel,
};
use serde::{Deserialize, Serialize};
use std::{io::Read, time::Instant};

const NAME_ATTRIBUTE: &str = "wheel_led_slot_name";
const DIRECTION_ATTRIBUTE: &str = "wheel_led_direction";
const COLORS_ATTRIBUTE: &str = "wheel_led_colors";

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct SlotName {
    pub name: [u8; 8],
    pub connection: Option<[u64; 6]>,
}

impl SlotName {
    pub(crate) fn encode(name: &str) -> Option<[u8; 8]> {
        if name.len() > 8 || !name.bytes().all(|byte| (0x20..=0x7e).contains(&byte)) {
            return None;
        }
        let mut encoded = [0; 8];
        encoded[..name.len()].copy_from_slice(name.as_bytes());
        Some(encoded)
    }

    pub(crate) fn decode(name: &[u8; 8]) -> Option<&str> {
        let len = name.iter().position(|byte| *byte == 0).unwrap_or(8);
        if !name[len..].iter().all(|byte| *byte == 0)
            || !name[..len].iter().all(|byte| (0x20..=0x7e).contains(byte))
        {
            return None;
        }
        std::str::from_utf8(&name[..len]).ok()
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct SlotPattern {
    pub direction: u8,
    pub colors: [[u8; 3]; 10],
    pub direction_connection: Option<[u64; 6]>,
    pub colors_connection: Option<[u64; 6]>,
}

impl SlotPattern {
    pub(crate) fn parse_color(value: &str) -> Option<[u8; 3]> {
        if value.len() != 6 || !value.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return None;
        }
        let mut color = [0; 3];
        for (index, channel) in color.iter_mut().enumerate() {
            *channel = u8::from_str_radix(&value[index * 2..index * 2 + 2], 16).ok()?;
        }
        Some(color)
    }

    pub(crate) fn color_hex([r, g, b]: [u8; 3]) -> String {
        format!("{r:02X}{g:02X}{b:02X}")
    }

    pub(crate) fn writable(self) -> bool {
        self.direction_connection.is_some() && self.colors_connection.is_some()
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct LightingSlot {
    pub effect: LightingEffect,
    pub slot_identity: [u64; 6],
    pub name: Option<SlotName>,
    pub pattern: Option<SlotPattern>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum SlotEdit {
    Name([u8; 8]),
    Pattern {
        direction: u8,
        colors: [[u8; 3]; 10],
    },
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct LightingSlotChange {
    pub expected: LightingSlot,
    pub edit: SlotEdit,
}

impl LightingSlotChange {
    pub(super) fn matches_before(self, settings: Settings) -> bool {
        settings.lighting_slot == Some(self.expected)
    }

    pub(super) fn matches_after(self, settings: Settings) -> bool {
        let mut expected = self.expected;
        match self.edit {
            SlotEdit::Name(name) => {
                let Some(previous) = expected.name.as_mut() else {
                    return false;
                };
                previous.name = name;
            }
            SlotEdit::Pattern { direction, colors } => {
                let Some(previous) = expected.pattern.as_mut() else {
                    return false;
                };
                previous.direction = direction;
                previous.colors = colors;
            }
        }
        settings.lighting_slot == Some(expected)
    }
}

fn bounded_line(file: &File, max: usize) -> Option<String> {
    let mut value = String::new();
    file.take((max + 2) as u64)
        .read_to_string(&mut value)
        .ok()?;
    if let Some(line) = value.strip_suffix('\n') {
        (line.len() <= max).then(|| line.to_owned())
    } else {
        (value.len() <= max).then_some(value)
    }
}

fn parse_colors(value: &str) -> Option<[[u8; 3]; 10]> {
    let mut fields = value.split_ascii_whitespace();
    let mut colors = [[0; 3]; 10];
    for color in &mut colors {
        *color = SlotPattern::parse_color(fields.next()?)?;
    }
    fields.next().is_none().then_some(colors)
}

impl BoundWheel<'_> {
    pub(super) fn lighting_slot(
        &self,
        profile: Option<WheelProfile>,
        effect: LightingEffect,
    ) -> Option<LightingSlot> {
        let slot = effect.active_slot?;
        if !self.driver.rs50_lightsync
            || !self.desktop_allowed(profile)
            || effect.effect != slot + 5
        {
            return None;
        }
        let root = self.observed.path();
        let slot_reader = attribute(&root.join(LED_SLOT_ATTRIBUTE), false).ok()?;
        if decimal(&slot_reader) != Some(u16::from(slot)) {
            return None;
        }
        let slot_identity = self.connection(&slot_reader)?;
        let name = (|| {
            let path = root.join(NAME_ATTRIBUTE);
            let reader = attribute(&path, false).ok()?;
            Some(SlotName {
                name: SlotName::encode(&bounded_line(&reader, 8)?)?,
                connection: self.writable_connection(&path, &reader),
            })
        })();
        let pattern = (|| {
            let direction_path = root.join(DIRECTION_ATTRIBUTE);
            let colors_path = root.join(COLORS_ATTRIBUTE);
            let direction_reader = attribute(&direction_path, false).ok()?;
            let colors_reader = attribute(&colors_path, false).ok()?;
            Some(SlotPattern {
                direction: decimal(&direction_reader).filter(|value| *value <= 3)? as u8,
                colors: parse_colors(&bounded_line(&colors_reader, 69)?)?,
                direction_connection: self.writable_connection(&direction_path, &direction_reader),
                colors_connection: self.writable_connection(&colors_path, &colors_reader),
            })
        })();
        let current_slot = attribute(&root.join(LED_SLOT_ATTRIBUTE), false).ok()?;
        if (name.is_none() && pattern.is_none())
            || self.connection(&current_slot) != Some(slot_identity)
            || decimal(&current_slot) != Some(u16::from(slot))
            || self.lighting_effect(profile) != Some(effect)
            || !self.current()
        {
            return None;
        }
        Some(LightingSlot {
            effect,
            slot_identity,
            name,
            pattern,
        })
    }
}

pub(super) fn apply_lighting_slot(
    wheel: &BoundWheel<'_>,
    before: Settings,
    change: LightingSlotChange,
    deadline: Instant,
    writing: impl FnOnce(),
    mut write: impl FnMut(&mut File, &[u8]) -> io::Result<usize>,
) -> Result<Settings> {
    let root = wheel.observed.path();
    let uncertain = || {
        Error::Unavailable(
            "The custom lighting slot may have changed. Refresh wheel before retrying.".into(),
        )
    };
    let open = |attribute_name: &str, connection: Option<[u64; 6]>| {
        let expected = connection.ok_or_else(stale_wheel)?;
        let writer = attribute(&root.join(attribute_name), true)?;
        if wheel.connection(&writer) != Some(expected) {
            return Err(stale_wheel());
        }
        Ok(writer)
    };
    if !change.matches_before(before) || wheel.read() != Some(before) || Instant::now() >= deadline
    {
        return Err(stale_wheel());
    }
    match change.edit {
        SlotEdit::Name(name) => {
            let name_text = SlotName::decode(&name).ok_or_else(|| {
                Error::Protocol(
                    "Choose a slot name of at most eight printable ASCII characters.".into(),
                )
            })?;
            let previous = change.expected.name.ok_or_else(stale_wheel)?;
            let mut writer = open(NAME_ATTRIBUTE, previous.connection)?;
            if change.matches_after(before) {
                return Ok(before);
            }
            if wheel.read() != Some(before) {
                return Err(stale_wheel());
            }
            writing();
            if Instant::now() >= deadline {
                return Err(Error::Timeout);
            }
            let value = format!("{name_text}\n");
            if write(&mut writer, value.as_bytes()).map_err(|_| uncertain())? != value.len() {
                return Err(uncertain());
            }
        }
        SlotEdit::Pattern { direction, colors } => {
            if direction > 3 {
                return Err(Error::Protocol(
                    "Choose a custom lighting direction from 0 to 3.".into(),
                ));
            }
            let previous = change
                .expected
                .pattern
                .filter(|pattern| pattern.writable())
                .ok_or_else(stale_wheel)?;
            let mut direction_writer = open(DIRECTION_ATTRIBUTE, previous.direction_connection)?;
            let mut colors_writer = open(COLORS_ATTRIBUTE, previous.colors_connection)?;
            if change.matches_after(before) {
                return Ok(before);
            }
            if wheel.read() != Some(before) {
                return Err(stale_wheel());
            }
            writing();
            if Instant::now() >= deadline {
                return Err(Error::Timeout);
            }
            // Each driver setter re-applies the full slot with its cached sibling.
            // A color-only edit avoids uploading potentially stale cached colors.
            if direction != previous.direction {
                let value = format!("{direction}\n");
                if write(&mut direction_writer, value.as_bytes()).map_err(|_| uncertain())?
                    != value.len()
                {
                    return Err(uncertain());
                }
                let intermediate = LightingSlotChange {
                    edit: SlotEdit::Pattern {
                        direction,
                        colors: previous.colors,
                    },
                    ..change
                };
                let after_direction = wheel.read().ok_or_else(uncertain)?;
                if !intermediate.matches_after(after_direction) || Instant::now() >= deadline {
                    return Err(uncertain());
                }
            }
            let mut value = colors.map(SlotPattern::color_hex).join(" ");
            value.push('\n');
            if write(&mut colors_writer, value.as_bytes()).map_err(|_| uncertain())? != value.len()
            {
                return Err(uncertain());
            }
        }
    }
    let after = wheel.read().ok_or_else(uncertain)?;
    if !change.matches_after(after) {
        return Err(uncertain());
    }
    Ok(after)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::devices::wheel::{observations, tests::interface};
    use std::{fs, io::Write, time::Duration};

    const COLORS: &str = "112233 223344 334455 445566 556677 667788 778899 8899AA 99AABB AABBCC";

    #[test]
    fn slot_names_and_colors_are_strict_and_preserve_spaces() {
        let name = SlotName::encode(" A B ").unwrap();
        assert_eq!(SlotName::decode(&name), Some(" A B "));
        assert_eq!(SlotName::decode(&SlotName::encode("").unwrap()), Some(""));
        assert!(SlotName::encode("123456789").is_none());
        assert!(SlotName::encode("A\nB").is_none());
        assert!(SlotName::encode("Å").is_none());
        assert!(SlotName::decode(b"A\0B\0\0\0\0\0").is_none());
        assert_eq!(parse_colors(COLORS).unwrap()[9], [0xaa, 0xbb, 0xcc]);
        assert!(parse_colors(&format!("{COLORS} 010203")).is_none());
        assert!(parse_colors(&COLORS[..62]).is_none());
        assert!(parse_colors(&COLORS.replace("112233", "11223Z")).is_none());
    }

    #[test]
    fn active_rgb_pattern_checks_both_writes_and_stale_slot() {
        let root = tempfile::tempdir().unwrap();
        let sysfs = root.path();
        let wheel = interface(sysfs, "hidraw1", "1-1", "C276", "logitech-dd");
        fs::write(
            wheel.parent().unwrap().join("product"),
            "RS50 Base for PlayStation/PC",
        )
        .unwrap();
        for (file, value) in [
            ("wheel_range", "540"),
            ("wheel_mode", "desktop"),
            ("wheel_profile", "0"),
            ("wheel_led_effect", "5"),
            (LED_SLOT_ATTRIBUTE, "2"),
            (NAME_ATTRIBUTE, "Old name"),
            (DIRECTION_ATTRIBUTE, "0"),
            (COLORS_ATTRIBUTE, COLORS),
        ] {
            fs::write(wheel.join(file), format!("{value}\n")).unwrap();
        }
        let (devices, connections) = crate::devices::discover_with_connections(sysfs);
        let (selected, before) = observations(sysfs, &devices[0], &connections)
            .next()
            .unwrap();
        let old = before.lighting_slot.unwrap();
        assert_eq!(old.effect.effect, 7);
        assert_eq!(old.pattern.unwrap().colors[0], [0x11, 0x22, 0x33]);
        let colors = [[0x12, 0x34, 0x56]; 10];
        let change = LightingSlotChange {
            expected: old,
            edit: SlotEdit::Pattern {
                direction: 2,
                colors,
            },
        };
        let deadline = || Instant::now() + Duration::from_secs(2);
        let mut writes = 0;
        let after = apply_lighting_slot(
            &selected,
            before,
            change,
            deadline(),
            || {},
            |file, bytes| {
                writes += 1;
                if writes == 1 {
                    assert_eq!(
                        selected.connection(file),
                        old.pattern.unwrap().direction_connection
                    );
                    assert_eq!(bytes, b"2\n");
                    file.write(bytes)
                } else {
                    assert_eq!(
                        selected.connection(file),
                        old.pattern.unwrap().colors_connection
                    );
                    assert_eq!(bytes, format!("{}\n", ["123456"; 10].join(" ")).as_bytes());
                    file.write(bytes)
                }
            },
        )
        .unwrap();
        assert_eq!(writes, 2);
        assert!(change.matches_after(after));
        let rename = LightingSlotChange {
            expected: after.lighting_slot.unwrap(),
            edit: SlotEdit::Name(SlotName::encode("New name").unwrap()),
        };
        let renamed = apply_lighting_slot(
            &selected,
            after,
            rename,
            deadline(),
            || {},
            |file, bytes| {
                assert_eq!(bytes, b"New name\n");
                file.write(bytes)
            },
        )
        .unwrap();
        assert!(rename.matches_after(renamed));
        let colors = [[0x45, 0x67, 0x89]; 10];
        let color_only = LightingSlotChange {
            expected: renamed.lighting_slot.unwrap(),
            edit: SlotEdit::Pattern {
                direction: 2,
                colors,
            },
        };
        let mut writes = 0;
        let renamed = apply_lighting_slot(
            &selected,
            renamed,
            color_only,
            deadline(),
            || {},
            |file, bytes| {
                writes += 1;
                assert_eq!(
                    selected.connection(file),
                    color_only.expected.pattern.unwrap().colors_connection
                );
                assert_eq!(bytes, format!("{}\n", ["456789"; 10].join(" ")).as_bytes());
                file.write(bytes)
            },
        )
        .unwrap();
        assert_eq!(
            writes, 1,
            "a color-only edit must not upload cached colors through the direction setter"
        );
        assert!(color_only.matches_after(renamed));
        let change = LightingSlotChange {
            expected: renamed.lighting_slot.unwrap(),
            edit: SlotEdit::Pattern {
                direction: 3,
                colors: [[0; 3]; 10],
            },
        };
        let mut writes = 0;
        let result = apply_lighting_slot(
            &selected,
            renamed,
            change,
            deadline(),
            || {},
            |file, bytes| {
                writes += 1;
                if writes == 1 {
                    let written = file.write(bytes)?;
                    fs::write(wheel.join(LED_SLOT_ATTRIBUTE), "3\n")?;
                    Ok(written)
                } else {
                    panic!("a different slot must prevent the color write")
                }
            },
        );
        assert!(result.unwrap_err().to_string().contains("may have changed"));
        assert_eq!(writes, 1);
        assert!(
            apply_lighting_slot(
                &selected,
                renamed,
                change,
                deadline(),
                || panic!("stale plan"),
                |_, _| unreachable!()
            )
            .is_err()
        );
        fs::write(wheel.join(LED_SLOT_ATTRIBUTE), "2\n").unwrap();
        let before = selected.read().unwrap();
        let change = LightingSlotChange {
            expected: before.lighting_slot.unwrap(),
            edit: SlotEdit::Pattern {
                direction: 1,
                colors: [[0; 3]; 10],
            },
        };
        let mut writes = 0;
        let failed = apply_lighting_slot(
            &selected,
            before,
            change,
            deadline(),
            || {},
            |file, bytes| {
                writes += 1;
                if writes == 1 {
                    file.write(bytes)
                } else {
                    Err(io::Error::other("write failed"))
                }
            },
        );
        assert!(failed.unwrap_err().to_string().contains("may have changed"));
        assert_eq!(writes, 2);
        let before = selected.read().unwrap();
        assert_eq!(
            before.lighting_slot.unwrap().pattern.unwrap().colors,
            colors
        );
        let change = LightingSlotChange {
            expected: before.lighting_slot.unwrap(),
            edit: SlotEdit::Pattern {
                direction: 0,
                colors: [[0; 3]; 10],
            },
        };
        let failed = apply_lighting_slot(
            &selected,
            before,
            change,
            deadline(),
            || {},
            |file, bytes| {
                if bytes.len() == 2 {
                    file.write(bytes)
                } else {
                    Ok(bytes.len())
                }
            },
        );
        assert!(failed.unwrap_err().to_string().contains("may have changed"));
        let previous = selected.read().unwrap();
        let requested = LightingSlotChange {
            expected: previous.lighting_slot.unwrap(),
            edit: SlotEdit::Pattern {
                direction: 1,
                colors: [[0; 3]; 10],
            },
        };
        let old_colors = fs::read(wheel.join(COLORS_ATTRIBUTE)).unwrap();
        fs::rename(wheel.join(COLORS_ATTRIBUTE), wheel.join("old-led-colors")).unwrap();
        fs::write(wheel.join(COLORS_ATTRIBUTE), old_colors).unwrap();
        assert!(
            apply_lighting_slot(
                &selected,
                previous,
                requested,
                deadline(),
                || panic!("replaced attribute"),
                |_, _| unreachable!()
            )
            .is_err()
        );
        fs::write(wheel.join("wheel_profile"), "3\n").unwrap();
        fs::write(wheel.join("wheel_mode"), "onboard\n").unwrap();
        assert!(selected.read().unwrap().lighting_slot.is_none());
        fs::write(wheel.join("wheel_profile"), "0\n").unwrap();
        fs::write(wheel.join("wheel_mode"), "desktop\n").unwrap();
        fs::write(wheel.join("wheel_led_effect"), "1\n").unwrap();
        assert!(selected.read().unwrap().lighting_slot.is_none());
    }
}
