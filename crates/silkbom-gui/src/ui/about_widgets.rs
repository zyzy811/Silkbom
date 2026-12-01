//! 「关于」卡片使用的仓库链接身份与图标。
//!
//! 图标 PNG 为白色剪影，预加载成纹理后按主题着色，再与文字一起画进按钮。
//! 必须走纹理而非字节源：字节源在按钮里会显示异步加载占位的「…」。

use std::sync::OnceLock;

use egui::{vec2, ColorImage, Image, TextureHandle, TextureOptions, Ui};

use crate::theme::{gitee_mark_tint, github_mark_tint, ICON_REGULAR};

const GITHUB_ICON_PNG: &[u8] =
    include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/github.png"));
const GITEE_ICON_PNG: &[u8] =
    include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/gitee.png"));

/// GitHub 仓库地址。
pub const REPO_URL: &str = "https://github.com/zyzy811/Silkbom";
/// Gitee 镜像仓库地址。
pub const GITEE_REPO_URL: &str = "https://gitee.com/zy811/Silkbom";

/// 关于页展示的两个仓库。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Repo {
    Gitee,
    GitHub,
}

fn icon_image(repo: Repo) -> &'static ColorImage {
    static GITHUB: OnceLock<ColorImage> = OnceLock::new();
    static GITEE: OnceLock<ColorImage> = OnceLock::new();
    let slot = match repo {
        Repo::GitHub => &GITHUB,
        Repo::Gitee => &GITEE,
    };
    slot.get_or_init(|| {
        let decoded = image::load_from_memory_with_format(repo.png(), image::ImageFormat::Png)
            .expect("decode embedded repository icon")
            .to_rgba8();
        let (width, height) = decoded.dimensions();
        ColorImage::from_rgba_unmultiplied([width as usize, height as usize], decoded.as_raw())
    })
}

impl Repo {
    pub fn url(self) -> &'static str {
        match self {
            Self::Gitee => GITEE_REPO_URL,
            Self::GitHub => REPO_URL,
        }
    }

    /// 按钮文案 key；与更新源下拉复用品牌名字段。
    pub fn label_key(self) -> &'static str {
        match self {
            Self::Gitee => "app.source.gitee",
            Self::GitHub => "app.source.github",
        }
    }

    fn png(self) -> &'static [u8] {
        match self {
            Self::Gitee => GITEE_ICON_PNG,
            Self::GitHub => GITHUB_ICON_PNG,
        }
    }

    fn key(self) -> &'static str {
        match self {
            Self::Gitee => "gitee",
            Self::GitHub => "github",
        }
    }

    /// 仓库图标：白色剪影按主题着色，尺寸与常规图标一致。
    pub fn icon(self, ui: &Ui) -> Image<'static> {
        let texture: TextureHandle = ui.ctx().load_texture_cached(
            format!("silkbom-{}-icon", self.key()),
            ui.scope_id().with(format!("{}-icon", self.key())),
            icon_image(self).clone(),
            TextureOptions::LINEAR,
        );
        let tint = match self {
            Self::Gitee => gitee_mark_tint(ui.ctx()),
            Self::GitHub => github_mark_tint(ui.ctx()),
        };
        Image::from_texture((texture.id(), vec2(ICON_REGULAR, ICON_REGULAR))).tint(tint)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repo_urls_match_the_project_mirrors() {
        assert_eq!(Repo::GitHub.url(), "https://github.com/zyzy811/Silkbom");
        assert_eq!(Repo::Gitee.url(), "https://gitee.com/zy811/Silkbom");
    }

    #[test]
    fn repo_labels_have_dictionary_keys() {
        assert_eq!(Repo::Gitee.label_key(), "app.source.gitee");
        assert_eq!(Repo::GitHub.label_key(), "app.source.github");
    }
}
