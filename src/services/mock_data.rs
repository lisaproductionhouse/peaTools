//! Dữ liệu giả lập — thay bằng kết quả quét / xử lý thật khi nối logic.
//! Mọi dữ liệu cố định theo seed nên các lần chạy luôn cho kết quả giống nhau.

use std::path::PathBuf;

use crate::domain::{
    CapacityKind, ConflictPolicy, ExtensionFilter, JunkItem, JunkKind, LogEntry, LogStatus,
    SizedItem, TransferMode, TransferRequest, TreeEntry,
};

const KB: u64 = 1024;
const MB: u64 = 1024 * KB;
const GB: u64 = 1024 * MB;

/// Bộ sinh số giả ngẫu nhiên đơn giản (LCG).
struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        self.0 >> 33
    }

    fn between(&mut self, low: u64, high: u64) -> u64 {
        low + self.next() % (high - low + 1)
    }
}

/// Các đuôi có trong dữ liệu mẫu khi không lọc theo đuôi ("Tất cả file").
const SAMPLE_EXTENSIONS: [&str; 6] = ["arw", "cr3", "jpg", "png", "mp4", "xmp"];

fn filtered_extensions(filter: &ExtensionFilter) -> Vec<String> {
    match filter {
        ExtensionFilter::All => SAMPLE_EXTENSIONS.map(String::from).to_vec(),
        ExtensionFilter::Only(extensions) => extensions.clone(),
    }
}

/// Tên file mẫu cho màn hình List: 6 file cho mỗi đuôi.
pub fn list_names(filter: &ExtensionFilter) -> Vec<String> {
    let extensions = filtered_extensions(filter);
    extensions
        .iter()
        .enumerate()
        .flat_map(|(index, ext)| {
            (1..=6u32).map(move |n| format!("DSC_{:04}.{ext}", index as u32 * 100 + n))
        })
        .collect()
}

/// Cây thư mục mẫu cho màn hình List (kiểu "Cây thư mục"): vài thư mục con lồng nhau, mỗi nơi vài
/// file theo các đuôi đang lọc.
pub fn list_tree(filter: &ExtensionFilter) -> Vec<TreeEntry> {
    let extensions = filtered_extensions(filter);
    let files = |folder: u32, count: u32| -> Vec<TreeEntry> {
        extensions
            .iter()
            .enumerate()
            .flat_map(|(index, ext)| {
                (1..=count).map(move |n| {
                    let number = folder * 1000 + index as u32 * 10 + n;
                    TreeEntry::file(format!("DSC_{number:04}.{ext}"))
                })
            })
            .collect()
    };

    let mut reception = files(2, 2);
    reception.push(TreeEntry::dir("Details", files(3, 1)));

    vec![
        TreeEntry::dir("01_Ceremony", files(1, 2)),
        TreeEntry::dir("02_Reception", reception),
        TreeEntry::dir("Exports", files(4, 1)),
    ]
}

const ORPHAN_SIDECARS: [&str; 7] = [
    "Day1/DSC_0412.xmp",
    "Day1/DSC_0413.cos",
    "Day2/DSC_1021.pp3",
    "Day2/DSC_1022.xmp",
    "Selects/DSC_0007.xmp",
    "Day3/DSC_2200.dop",
    "Day3/DSC_2201.xmp",
];

const NON_RAW_IMAGES: [&str; 9] = [
    "Day1/IMG_0001.jpg",
    "Day1/IMG_0002.jpg",
    "Day1/Export/final_01.png",
    "Day2/IMG_0140.jpeg",
    "Day2/IMG_0141.jpg",
    "Day2/scan_0003.tif",
    "Day3/IMG_2301.heic",
    "Day3/IMG_2302.jpg",
    "Day3/Export/final_09.png",
];

const DUPLICATES: [(&str, &str); 6] = [
    ("Backup/DSC_0100 (1).ARW", "Day1/DSC_0100.ARW"),
    ("Backup/DSC_0101 (1).ARW", "Day1/DSC_0101.ARW"),
    ("Day2/DSC_1021 - Copy.ARW", "Day2/DSC_1021.ARW"),
    ("Day2/DSC_1022 - Copy.ARW", "Day2/DSC_1022.ARW"),
    ("Day3/DSC_2200_copy.ARW", "Day3/DSC_2200.ARW"),
    ("Day3/DSC_2201_copy.ARW", "Day3/DSC_2201.ARW"),
];

/// Kết quả quét file rác mẫu cho từng loại.
pub fn scan_junk(kind: JunkKind) -> Vec<JunkItem> {
    match kind {
        JunkKind::OrphanSidecar => sized_paths(&ORPHAN_SIDECARS, 11, 2 * KB, 40 * KB),
        JunkKind::NonRaw => sized_paths(&NON_RAW_IMAGES, 22, 2 * MB, 14 * MB),
        JunkKind::Duplicate => {
            let mut rng = Lcg(33);
            DUPLICATES
                .iter()
                .map(|(path, original)| JunkItem {
                    path: (*path).to_owned(),
                    size: rng.between(24 * MB, 48 * MB),
                    duplicate_of: Some((*original).to_owned()),
                })
                .collect()
        }
    }
}

fn sized_paths(paths: &[&str], seed: u64, low: u64, high: u64) -> Vec<JunkItem> {
    let mut rng = Lcg(seed);
    paths
        .iter()
        .map(|path| JunkItem {
            path: (*path).to_owned(),
            size: rng.between(low, high),
            duplicate_of: None,
        })
        .collect()
}

const FOLDER_NAMES: [&str; 8] = [
    "Wedding_Ceremony",
    "Wedding_Party",
    "Portraits_Studio",
    "Product_Shoot",
    "Travel_Hanoi",
    "Travel_Sapa",
    "Event_Gala",
    "Family_Tet",
];

/// Danh sách mục + dung lượng mẫu cho màn hình Dung lượng (đã sắp theo tên).
pub fn capacity_items(kind: CapacityKind, sources: &[PathBuf]) -> Vec<SizedItem> {
    let (count, low, high, seed) = match kind {
        CapacityKind::Folder => (16usize, GB + GB / 5, 18 * GB, 5),
        CapacityKind::Video => (36, 300 * MB, 6 * GB, 6),
        CapacityKind::Photo => (150, 8 * MB, 80 * MB, 7),
    };
    let mut rng = Lcg(seed);

    (0..count)
        .map(|index| {
            let name = match kind {
                CapacityKind::Folder => {
                    format!(
                        "{:02}_{}",
                        index + 1,
                        FOLDER_NAMES[index % FOLDER_NAMES.len()]
                    )
                }
                CapacityKind::Video => format!("C{:04}.MP4", index + 1),
                CapacityKind::Photo => format!("DSC_{:04}.JPG", index + 1),
            };
            let path = match sources.get(index % sources.len().max(1)) {
                Some(source) => source.join(&name),
                None => PathBuf::from(&name),
            };
            SizedItem {
                name,
                path,
                size: rng.between(low, high),
            }
        })
        .collect()
}

/// Nhật ký mẫu của một lần sao chép / di chuyển, phản ánh đúng tuỳ chọn người dùng chọn.
pub fn transfer_log(request: &TransferRequest) -> Vec<LogEntry> {
    let ext = request
        .extensions
        .first()
        .map_or_else(|| "ARW".to_owned(), |ext| ext.to_ascii_uppercase());
    let mut rng = Lcg(7);

    (1..=24u32)
        .map(|n| {
            let stem = format!("DSC_{:04}", 100 + n * 3);
            let name = format!("{stem}.{ext}");
            let size = rng.between(22 * MB, 52 * MB);
            let dest = request.dest_dir.join(&name).display().to_string();

            let (status, detail) = if n % 6 == 0 {
                // Cứ 6 file thì có 1 file trùng tên ở đích.
                match request.on_conflict {
                    ConflictPolicy::Overwrite => (LogStatus::Overwritten, dest),
                    ConflictPolicy::Skip => (LogStatus::Skipped, String::new()),
                    ConflictPolicy::Rename => (LogStatus::Renamed, format!("{stem} (1).{ext}")),
                }
            } else {
                let status = match request.mode {
                    TransferMode::Copy => LogStatus::Copied,
                    TransferMode::Move => LogStatus::Moved,
                };
                (status, dest)
            };
            LogEntry {
                status,
                name,
                detail,
                size,
            }
        })
        .collect()
}

/// Nhật ký mẫu hiển thị sẵn ở màn hình Files trước khi chạy lần nào.
pub fn sample_file_log() -> Vec<LogEntry> {
    let rows: [(LogStatus, &str, &str, u64); 12] = [
        (
            LogStatus::Copied,
            "DSC_0412.ARW",
            r"D:\Delivery\Selects_RAW\DSC_0412.ARW",
            31 * MB,
        ),
        (
            LogStatus::Copied,
            "DSC_0415.ARW",
            r"D:\Delivery\Selects_RAW\DSC_0415.ARW",
            32 * MB,
        ),
        (
            LogStatus::Copied,
            "DSC_0421.ARW",
            r"D:\Delivery\Selects_RAW\DSC_0421.ARW",
            30 * MB,
        ),
        (
            LogStatus::Renamed,
            "DSC_0433.ARW",
            "DSC_0433 (1).ARW",
            33 * MB,
        ),
        (
            LogStatus::Copied,
            "DSC_0440.ARW",
            r"D:\Delivery\Selects_RAW\DSC_0440.ARW",
            31 * MB,
        ),
        (LogStatus::Skipped, "DSC_0447.ARW", "", 29 * MB),
        (
            LogStatus::Copied,
            "DSC_0452.ARW",
            r"D:\Delivery\Selects_RAW\DSC_0452.ARW",
            34 * MB,
        ),
        (
            LogStatus::Overwritten,
            "DSC_0460.ARW",
            r"D:\Delivery\Selects_RAW\DSC_0460.ARW",
            32 * MB,
        ),
        (
            LogStatus::Failed,
            "DSC_0468.ARW",
            "Access is denied. (os error 5)",
            31 * MB,
        ),
        (
            LogStatus::Copied,
            "DSC_0475.ARW",
            r"D:\Delivery\Selects_RAW\DSC_0475.ARW",
            30 * MB,
        ),
        (LogStatus::Skipped, "DSC_0481.ARW", "", 33 * MB),
        (
            LogStatus::Copied,
            "DSC_0490.ARW",
            r"D:\Delivery\Selects_RAW\DSC_0490.ARW",
            32 * MB,
        ),
    ];
    rows.into_iter()
        .map(|(status, name, detail, size)| LogEntry {
            status,
            name: name.to_owned(),
            detail: detail.to_owned(),
            size,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::FilterSource;

    fn request(on_conflict: ConflictPolicy, mode: TransferMode) -> TransferRequest {
        TransferRequest {
            source_dir: PathBuf::from("src"),
            dest_dir: PathBuf::from("dest"),
            filter: None::<FilterSource>,
            exact_ext: false,
            extensions: vec!["arw".into()],
            on_conflict,
            mode,
        }
    }

    #[test]
    fn list_has_six_names_per_extension() {
        let names = list_names(&ExtensionFilter::Only(vec![
            "arw".to_owned(),
            "jpg".to_owned(),
        ]));
        assert_eq!(names.len(), 12);
        assert_eq!(names[0], "DSC_0001.arw");
        assert_eq!(names[6], "DSC_0101.jpg");
    }

    #[test]
    fn list_without_filter_uses_the_sample_extensions() {
        let names = list_names(&ExtensionFilter::All);
        assert_eq!(names.len(), SAMPLE_EXTENSIONS.len() * 6);
        assert!(names.iter().any(|name| name.ends_with(".jpg")));
        assert!(names.iter().any(|name| name.ends_with(".arw")));
    }

    #[test]
    fn list_tree_nests_folders_and_keeps_only_filtered_files() {
        let filter = ExtensionFilter::Only(vec!["arw".into(), "jpg".into(), "png".into()]);
        let tree = list_tree(&filter);

        let TreeEntry::Dir { name, entries } = &tree[1] else {
            panic!("expected a folder")
        };
        assert_eq!(name, "02_Reception");
        assert!(
            entries
                .iter()
                .any(|entry| matches!(entry, TreeEntry::Dir { name, .. } if name == "Details"))
        );

        let files = crate::domain::file_names(&tree);
        assert_eq!(files.len(), 18);
        assert!(files.iter().all(|name| {
            name.ends_with(".arw") || name.ends_with(".jpg") || name.ends_with(".png")
        }));
    }

    #[test]
    fn junk_samples_match_their_kind() {
        assert!(
            scan_junk(JunkKind::OrphanSidecar)
                .iter()
                .all(|item| item.duplicate_of.is_none())
        );
        assert!(
            scan_junk(JunkKind::Duplicate)
                .iter()
                .all(|item| item.duplicate_of.is_some())
        );
        assert_eq!(scan_junk(JunkKind::NonRaw).len(), 9);
    }

    #[test]
    fn capacity_samples_are_sorted_and_spread_over_sources() {
        let sources = [PathBuf::from("a"), PathBuf::from("b")];
        let items = capacity_items(CapacityKind::Video, &sources);
        assert_eq!(items.len(), 36);
        assert!(items.windows(2).all(|pair| pair[0].name < pair[1].name));
        assert!(items[0].path.starts_with("a") && items[1].path.starts_with("b"));
    }

    #[test]
    fn transfer_log_follows_conflict_policy_and_mode() {
        let skip = transfer_log(&request(ConflictPolicy::Skip, TransferMode::Move));
        assert_eq!(
            skip.iter()
                .filter(|e| e.status == LogStatus::Skipped)
                .count(),
            4
        );
        assert!(skip.iter().any(|e| e.status == LogStatus::Moved));

        let rename = transfer_log(&request(ConflictPolicy::Rename, TransferMode::Copy));
        assert!(
            rename
                .iter()
                .any(|e| e.status == LogStatus::Renamed && e.detail.ends_with("(1).ARW"))
        );
        assert!(rename.iter().any(|e| e.status == LogStatus::Copied));
    }

    #[test]
    fn sample_log_shows_every_status() {
        let log = sample_file_log();
        for status in [
            LogStatus::Copied,
            LogStatus::Renamed,
            LogStatus::Skipped,
            LogStatus::Overwritten,
            LogStatus::Failed,
        ] {
            assert!(log.iter().any(|entry| entry.status == status), "{status:?}");
        }
    }
}
