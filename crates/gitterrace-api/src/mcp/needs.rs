//! Which `[features]` and insights page each MCP tool needs, the same as its web route.

use gitterrace_config::{Config, Feature};

use crate::endpoints::Access;

/// One tool's row. Every field is required: a tool added without declaring its access does not
/// compile.
struct Need {
    name: &'static str,
    access: Access,
    features: &'static [Feature],
    page: Option<&'static str>,
}

/// What a tool needs on: the features and the insights page the web's `/api/v1` route of the
/// same answer needs. `api_enabled` is needed by every tool. A tool missing here is refused.
const TOOL_NEEDS: &[Need] = &[
    Need { name: "list_repos", access: Access::Public, features: &[], page: None },
    Need { name: "repo_overview", access: Access::Public, features: &[], page: None },
    Need { name: "log", access: Access::Public, features: &[], page: None },
    Need { name: "show_commit", access: Access::Public, features: &[], page: None },
    Need { name: "commit_sessions", access: Access::Local, features: &[], page: None },
    Need { name: "compare", access: Access::Public, features: &[Feature::Compare], page: None },
    Need {
        name: "worktree_diff",
        access: Access::Local,
        features: &[Feature::Worktree],
        page: None,
    },
    Need {
        name: "list_checkpoints",
        access: Access::Local,
        features: &[Feature::Worktree, Feature::Checkpoints],
        page: None,
    },
    Need { name: "work_state", access: Access::Local, features: &[Feature::Worktree], page: None },
    Need {
        name: "list_viewed",
        access: Access::Local,
        features: &[Feature::Worktree, Feature::Checkpoints],
        page: None,
    },
    Need {
        name: "list_findings",
        access: Access::Local,
        features: &[Feature::Worktree, Feature::ReviewBasket],
        page: None,
    },
    Need { name: "read_file", access: Access::Public, features: &[], page: None },
    Need { name: "resolve_permalink", access: Access::Public, features: &[], page: None },
    Need { name: "list_tree", access: Access::Public, features: &[], page: None },
    Need { name: "blame", access: Access::Public, features: &[Feature::Blame], page: None },
    Need {
        name: "contributors",
        access: Access::Public,
        features: &[Feature::Insights],
        page: Some("contributors"),
    },
    Need {
        name: "file_insight",
        access: Access::Public,
        features: &[Feature::Insights],
        page: None,
    },
    Need {
        name: "review_plan",
        access: Access::Public,
        features: &[Feature::Insights, Feature::ReviewPlan],
        page: None,
    },
    Need { name: "insight", access: Access::Public, features: &[Feature::Insights], page: None },
    Need {
        name: "list_insights",
        access: Access::Public,
        features: &[Feature::Insights],
        page: None,
    },
];

/// The tools that read agent transcripts: on only with `agents.enabled`, which is not a
/// `[features]` switch.
const NEEDS_AGENTS: &[&str] = &["commit_sessions"];

/// Who may call MCP tool `tool`, `None` for a tool with no row (which is refused).
pub fn tool_access(tool: &str) -> Option<Access> {
    TOOL_NEEDS.iter().find(|n| n.name == tool).map(|n| n.access)
}

/// Whether MCP tool `tool` is served for `repo` under `cfg`: `[features]` (`api_enabled`
/// included), the repository's overrides and the insights pages decide, as for the web API.
pub fn tool_on(cfg: &Config, repo: Option<&str>, tool: &str) -> bool {
    let Some(need) = TOOL_NEEDS.iter().find(|n| n.name == tool) else {
        return false;
    };
    cfg.feature_on(Feature::Api, repo)
        && (!NEEDS_AGENTS.contains(&tool) || cfg.agents_on())
        && need.features.iter().all(|f| cfg.feature_on(*f, repo))
        && need.page.is_none_or(|p| cfg.insight_page_on(p, repo))
}
