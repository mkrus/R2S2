slint::include_modules!();

mod actions;
mod app;
mod layout;
mod rich_text;
mod ui_state;
#[cfg(test)]
mod ui_test;

fn main() -> anyhow::Result<()> {
    env_logger::init();
    app::run()
}

#[cfg(test)]
mod bundle_tests {
    use std::path::PathBuf;

    const MANIFEST: &str = include_str!("../Cargo.toml");

    fn bundle_table() -> Vec<&'static str> {
        MANIFEST
            .lines()
            .skip_while(|line| line.trim() != "[package.metadata.bundle]")
            .skip(1)
            .take_while(|line| !line.starts_with('['))
            .collect()
    }

    fn table_has(line: &str) -> bool {
        bundle_table().iter().any(|l| l.trim() == line)
    }

    fn workspace_root() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
    }

    fn icon_path() -> String {
        let icons: Vec<&str> = bundle_table()
            .into_iter()
            .filter(|l| l.trim_start().starts_with("icon"))
            .collect();
        assert_eq!(icons.len(), 1, "one icon line expected: {icons:?}");
        let start = icons[0].find('"').expect("quoted path") + 1;
        let end = icons[0].rfind('"').expect("quoted path");
        icons[0][start..end].to_string()
    }

    #[test]
    fn bundle_table_names_the_app() {
        assert!(table_has("name = \"R2S2\""));
        assert!(table_has("identifier = \"com.hupahup.r2s2\""));
        assert!(table_has("category = \"News\""));
    }

    #[test]
    fn bundle_table_takes_the_workspace_version() {
        assert!(!bundle_table().iter().any(|l| l.trim_start().starts_with("version")));
        let package: Vec<&str> = MANIFEST
            .lines()
            .skip_while(|line| line.trim() != "[package]")
            .skip(1)
            .take_while(|line| !line.starts_with('['))
            .collect();
        assert!(package
            .iter()
            .any(|l| l.split_whitespace().collect::<String>() == "version.workspace=true"));
    }

    #[test]
    fn bundle_icon_path_resolves_from_the_workspace_root() {
        let path = icon_path();
        assert!(!path.starts_with('.') && !path.starts_with('/'), "{path}");
        assert!(workspace_root().join(&path).is_file(), "{path}");
    }

    #[test]
    fn icon_file_is_an_icns_with_all_sizes() {
        let data = std::fs::read(workspace_root().join(icon_path())).unwrap();
        assert_eq!(&data[..4], b"icns");
        let be = |at: usize| u32::from_be_bytes(data[at..at + 4].try_into().unwrap()) as usize;
        assert_eq!(be(4), data.len(), "header length equals file size");
        let mut kinds = Vec::new();
        let mut png_1024 = None;
        let mut at = 8;
        while at < data.len() {
            let kind = std::str::from_utf8(&data[at..at + 4]).unwrap().to_string();
            let len = be(at + 4);
            assert!(len >= 8 && at + len <= data.len(), "chunk {kind} fits");
            if kind == "ic10" {
                png_1024 = Some(&data[at + 8..at + len]);
            }
            kinds.push(kind);
            at += len;
        }
        for want in [
            "ic04", "ic05", "ic11", "ic12", "ic07", "ic13", "ic08", "ic14", "ic09", "ic10",
        ] {
            assert!(kinds.iter().any(|k| k == want), "missing {want}: {kinds:?}");
        }
        let png = png_1024.unwrap();
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
        assert_eq!(&png[12..16], b"IHDR");
        assert_eq!(&png[16..20], &1024u32.to_be_bytes());
        assert_eq!(&png[20..24], &1024u32.to_be_bytes());
    }

    #[test]
    fn icon_drawings_sit_next_to_the_icns() {
        let folder = workspace_root().join(icon_path());
        let folder = folder.parent().unwrap();
        for name in ["r2s2.svg", "r2s2-32.svg", "r2s2-16.svg"] {
            let text = std::fs::read_to_string(folder.join(name)).unwrap();
            assert!(text.contains("<svg"), "{name}");
        }
    }
}
