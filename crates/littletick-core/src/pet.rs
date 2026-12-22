use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::models::PetSkinId;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PetAnimationState {
    Idle,
    TaskComplete,
    Reminder,
    Rest,
    AiComplete,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PetAnimationAsset {
    pub state: PetAnimationState,
    /// Relative path to a PNG image or sprite sheet inside the skin asset directory.
    pub file: String,
    pub frame_count: Option<u32>,
    pub frame_width: Option<u32>,
    pub frame_height: Option<u32>,
    pub fps: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PetSkinManifest {
    pub id: PetSkinId,
    pub display_name: String,
    pub author: Option<String>,
    pub license: Option<String>,
    pub animations: Vec<PetAnimationAsset>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PetSkinStatus {
    pub id: PetSkinId,
    pub display_name: String,
    pub available: bool,
    pub reason: Option<String>,
    pub manifest: Option<PetSkinManifest>,
}

/// Validates a user-provided local pet skin directory containing `manifest.json`.
/// Never generates placeholder artwork when assets are absent.
pub fn inspect_pet_skin(id: PetSkinId, custom_asset_dir: Option<&str>) -> PetSkinStatus {
    match id {
        PetSkinId::None => PetSkinStatus {
            id,
            display_name: "无桌宠".to_string(),
            available: true,
            reason: None,
            manifest: None,
        },
        PetSkinId::AmiyaDesi | PetSkinId::Lyra => {
            let display_name = match id {
                PetSkinId::AmiyaDesi => "Amiya_desi",
                PetSkinId::Lyra => "Lyra / 栖弦",
                PetSkinId::None => unreachable!(),
            }
            .to_string();

            let Some(dir_str) = custom_asset_dir.filter(|s| !s.trim().is_empty()) else {
                return PetSkinStatus {
                    id,
                    display_name,
                    available: false,
                    reason: Some("未配置本地角色资源目录（需包含 manifest.json 与 PNG/Sprite Sheet）".to_string()),
                    manifest: None,
                };
            };

            let manifest_path = Path::new(dir_str).join("manifest.json");
            let content = match std::fs::read_to_string(&manifest_path) {
                Ok(c) => c,
                Err(err) => {
                    return PetSkinStatus {
                        id,
                        display_name,
                        available: false,
                        reason: Some(format!("无法读取 manifest.json: {err}")),
                        manifest: None,
                    };
                }
            };

            let manifest: PetSkinManifest = match serde_json::from_str(&content) {
                Ok(m) => m,
                Err(err) => {
                    return PetSkinStatus {
                        id,
                        display_name,
                        available: false,
                        reason: Some(format!("manifest.json 格式无效: {err}")),
                        manifest: None,
                    };
                }
            };

            let missing_file = manifest.animations.iter().find(|a| {
                let candidate = Path::new(dir_str).join(&a.file);
                !candidate.exists()
            });
            if let Some(missing) = missing_file {
                return PetSkinStatus {
                    id,
                    display_name,
                    available: false,
                    reason: Some(format!("缺少动画资源文件: {}", missing.file)),
                    manifest: None,
                };
            }

            PetSkinStatus {
                id,
                display_name,
                available: true,
                reason: None,
                manifest: Some(manifest),
            }
        }
    }
}
