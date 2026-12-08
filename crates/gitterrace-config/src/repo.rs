//! The `[repo.NAME]` overrides: what one repository may narrow, parsed apart from the settings
//! table because they never add a setting of their own.

use crate::ConfigError;
use crate::features::Feature;

/// Overrides for one repository, matched by its folder name.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RepoOverride {
    /// Paths (globs) left out of every insight for this repository, added to `insights.exclude`.
    pub exclude: Vec<String>,
    /// Features `[repo.NAME.features]` turns off for this repository. An override only turns
    /// off: `true` is refused, so it never widens what the server-wide `[features]` serves.
    pub features_off: Vec<Feature>,
}

/// The features `[repo.NAME.features]` turns off. Unknown, server-wide or `true` keys are
/// errors naming the key.
pub(crate) fn repo_features(
    name: &str,
    t: Option<&toml::Value>,
) -> Result<Vec<Feature>, ConfigError> {
    let Some(t) = t else { return Ok(Vec::new()) };
    let t = t.as_table().ok_or_else(|| ConfigError::Expected {
        key: format!("repo.{name}.features"),
        expected: "a table".to_owned(),
    })?;
    let mut off = Vec::new();
    for (k, v) in t {
        let id = format!("repo.{name}.features.{k}");
        let f = Feature::from_key(k).ok_or_else(|| ConfigError::Invalid {
            key: id.clone(),
            why: "unknown feature".to_owned(),
        })?;
        if f.is_global_only() {
            return Err(ConfigError::Invalid {
                key: id,
                why: "a server-wide feature, set it under [features]".to_owned(),
            });
        }
        match v.as_bool() {
            Some(false) => off.push(f),
            Some(true) => {
                return Err(ConfigError::Invalid {
                    key: id,
                    why: "an override only turns a feature off, set it under [features]".to_owned(),
                });
            }
            None => {
                return Err(ConfigError::Expected { key: id, expected: "bool".to_owned() });
            }
        }
    }
    Ok(off)
}
