/// Built-in navigation module identifiers matching the primary application shell.
pub mod module_ids {
    pub const WORKSPACE: &str = "workspace";
    pub const CAMERA_STUDIO: &str = "camera_studio";
    pub const SCANNER: &str = "scanner";
    pub const VIEWER_3D: &str = "viewer3d";
    pub const PROJECT_MANAGER: &str = "project_manager";
    pub const EXPORT: &str = "export";
    pub const SETTINGS: &str = "settings";
    pub const ABOUT: &str = "about";
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ModuleSection {
    Primary,
    System,
}

impl ModuleSection {
    pub const ALL: [Self; 2] = [Self::Primary, Self::System];

    pub fn label(self) -> &'static str {
        match self {
            Self::Primary => "STUDIO",
            Self::System => "SYSTEM",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NavItem {
    pub id: String,
    pub title: String,
    pub icon: String,
    pub section: ModuleSection,
}
