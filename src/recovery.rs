//! Explicit copies of edited work; no service, filesystem or activation side effects.
use crate::{
    error::{Error, Result},
    model::{PROFILE_SCHEMA, Profile},
};

pub fn edited_copy(draft: &Profile, name: &str) -> Result<Profile> {
    draft.validate()?;
    let identity = Profile::new(name)?;
    let mut copy = draft.clone();
    copy.id = identity.id;
    copy.name = identity.name;
    copy.revision = 0;
    copy.persistent = false;
    copy.apply_on_activation = false;
    copy.follow_playback_eq = false;
    copy.follow_microphone = false;
    copy.follow_camera = false;
    copy.schema_version = PROFILE_SCHEMA;
    copy.validate()?;
    Ok(copy)
}
pub fn draft_export(draft: &Profile) -> Result<String> {
    let name = format!(
        "{} recovery",
        draft.name.chars().take(71).collect::<String>().trim_end()
    );
    let json = serde_json::to_string(&edited_copy(draft, &name)?)?;
    if json.len() > 1024 * 1024 {
        return Err(Error::Protocol(
            "Draft export exceeds the 1 MiB import limit".into(),
        ));
    }
    Ok(json)
}
