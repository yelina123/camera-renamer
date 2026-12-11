//! 端到端：模拟一张相机卡，从扫描到写盘走一遍完整流程。

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use ccr_core::camera::{camera_from_dir, ensure_media_dir, scan_cameras};
use ccr_core::importer::{collect_images, copy_into, has_duplicates, plan_names, Conflict};
use ccr_core::naming::{sort_items, FileItem, Rule, SortKey};

fn temp_dir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!(
        "ccr_it_{tag}_{}_{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

/// 造一张卡：DCIM/100MEDIA 里已有 3 张，最大编号 128
fn fake_card(tag: &str) -> (PathBuf, PathBuf) {
    let root = temp_dir(tag);
    let media = root.join("DCIM").join("100MEDIA");
    fs::create_dir_all(&media).unwrap();
    for n in [120u32, 121, 128] {
        fs::write(media.join(format!("100_{n:04}.jpeg")), format!("img-{n}")).unwrap();
    }
    fs::write(media.join("说明.txt"), "不是图片").unwrap();
    (root, media)
}

#[test]
fn scan_reads_last_number_and_extension() {
    let (root, media) = fake_card("scan");
    let cams = scan_cameras(Some(&[root.clone()]));
    assert_eq!(cams.len(), 1);
    let c = &cams[0];
    assert_eq!(c.folder, "100MEDIA");
    assert_eq!(c.prefix, "100_");
    assert_eq!(c.digits, 4);
    assert_eq!(c.last_num, 128);
    assert_eq!(c.count, 3, "非图片文件不该计数");
    assert_eq!(c.next_name(), "100_0129.jpeg");
    assert!(!c.overflow());
    assert_eq!(c.root, media);

    // 没有 DCIM 的目录返回空
    let empty = temp_dir("scan_empty");
    assert!(scan_cameras(Some(&[empty])).is_empty());

    // 显式指定目录也能解析
    assert!(camera_from_dir(&media).is_some());
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn overflow_is_flagged() {
    let root = temp_dir("overflow");
    let media = root.join("DCIM").join("100MEDIA");
    fs::create_dir_all(&media).unwrap();
    fs::write(media.join("100_9999.jpeg"), b"x").unwrap();
    let c = &scan_cameras(Some(&[root.clone()]))[0];
    assert_eq!(c.next_num(), 10000);
    assert!(c.overflow(), "9999 的下一号应当报警");
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn import_keeps_order_and_does_not_touch_source() {
    let (root, media) = fake_card("import");
    let src = temp_dir("import_src");
    for n in ["幻灯片 10.jpg", "幻灯片 1.jpg", "幻灯片 2.jpg"] {
        fs::write(src.join(n), n.as_bytes()).unwrap();
    }
    fs::write(src.join("readme.md"), b"x").unwrap();

    let (files, skipped) = collect_images(&[src.clone()]);
    assert_eq!(skipped, 1);
    let mut items: Vec<FileItem> = files.into_iter().map(FileItem::new).collect();
    sort_items(&mut items, SortKey::Name, true);
    assert_eq!(items[0].name(), "幻灯片 1.jpg");

    let cam = scan_cameras(Some(&[root.clone()])).remove(0);
    let rule = Rule {
        prefix: cam.prefix.clone(),
        start: cam.next_num(),
        end: 0,
        zfill: true,
        digits: cam.digits,
        fsuffix: String::new(),
        forcext: cam.ext.clone(),
    };
    let names = plan_names(&items, &rule);
    assert_eq!(
        names,
        vec!["100_0129.jpeg", "100_0130.jpeg", "100_0131.jpeg"]
    );
    assert!(!has_duplicates(&names));

    let rep = copy_into(&items, &names, &cam.root, Conflict::Skip, &mut |_, _| {});
    assert_eq!(rep.ok, 3);
    assert_eq!(rep.failed, 0);

    // 内容对得上（顺序 = 自然序）
    assert_eq!(
        fs::read(media.join("100_0129.jpeg")).unwrap(),
        "幻灯片 1.jpg".as_bytes()
    );
    assert_eq!(
        fs::read(media.join("100_0131.jpeg")).unwrap(),
        "幻灯片 10.jpg".as_bytes()
    );

    // 源文件还在
    assert!(src.join("幻灯片 1.jpg").exists());

    // 再导一次：全部跳过，不覆盖
    let rep2 = copy_into(&items, &names, &cam.root, Conflict::Skip, &mut |_, _| {});
    assert_eq!(rep2.skipped, 3);
    assert_eq!(rep2.ok, 0);

    // 编号接上了
    let cam2 = scan_cameras(Some(&[root.clone()])).remove(0);
    assert_eq!(cam2.last_num, 131);
    assert_eq!(cam2.next_name(), "100_0132.jpeg");

    let _ = fs::remove_dir_all(&root);
    let _ = fs::remove_dir_all(&src);
}

#[test]
fn modified_time_survives_copy() {
    let (root, media) = fake_card("mtime");
    let src = temp_dir("mtime_src");
    let f = src.join("a.jpg");
    fs::write(&f, b"hello").unwrap();
    let old = SystemTime::now() - Duration::from_secs(86_400 * 30);
    fs::File::options()
        .write(true)
        .open(&f)
        .unwrap()
        .set_modified(old)
        .unwrap();

    let items = vec![FileItem::new(&f)];
    let names = vec!["100_0129.jpeg".to_string()];
    let rep = copy_into(&items, &names, &media, Conflict::Skip, &mut |_, _| {});
    assert_eq!(rep.ok, 1);

    let copied = fs::metadata(media.join("100_0129.jpeg"))
        .unwrap()
        .modified()
        .unwrap();
    let diff = copied
        .duration_since(old)
        .or_else(|_| old.duration_since(copied))
        .unwrap_or_default();
    assert!(
        diff < Duration::from_secs(5),
        "复制应当保留修改时间，差 {diff:?}"
    );

    let _ = fs::remove_dir_all(&root);
    let _ = fs::remove_dir_all(&src);
}

#[test]
fn empty_card_gets_media_dir() {
    let root = temp_dir("empty_card");
    let media = ensure_media_dir(&root).unwrap();
    assert!(media.ends_with("DCIM/100MEDIA") || media.ends_with("DCIM\\100MEDIA"));
    assert!(media.is_dir());
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn writable_probe() {
    let d = temp_dir("writable");
    assert!(ccr_core::camera::is_writable(&d));
    let _ = fs::remove_dir_all(&d);
    // 目录没了就不可写
    assert!(!ccr_core::camera::is_writable(Path::new("/no/such/dir")));
}
