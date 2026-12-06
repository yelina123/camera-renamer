# -*- coding: utf-8 -*-
"""拖到图标启动的一键导入流程测试。"""
import os
import sys
import tempfile
import importlib.util

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
os.environ["HOME"] = tempfile.mkdtemp()

REPO = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, REPO)

from PySide6.QtWidgets import QApplication, QMessageBox

spec = importlib.util.spec_from_file_location("renamer_main", os.path.join(REPO, "main.py"))
m = importlib.util.module_from_spec(spec)
sys.modules["renamer_main"] = m
spec.loader.exec_module(m)

app = QApplication(sys.argv)

asked = []
orig_q = QMessageBox.question
orig_i = QMessageBox.information
orig_w = QMessageBox.warning
orig_c = QMessageBox.critical


def fake_question(*a, **k):
    asked.append(a[2] if len(a) > 2 else "")
    return QMessageBox.Yes


def fake_info(*a, **k):
    asked.append("INFO:" + (a[2] if len(a) > 2 else ""))
    return QMessageBox.Ok


_orig_confirm = m.ask_confirm
_orig_info = m.show_info


def install(answer=True):
    asked.clear()
    m.ask_confirm = lambda title, content, *a, **k: (asked.append(content), answer)[1]
    m.show_info = lambda title, content: asked.append("INFO:" + content)


def restore():
    m.ask_confirm = _orig_confirm
    m.show_info = _orig_info


def make_bundle(base, nums, photos):
    cam = os.path.join(base, "CAM", "DCIM", "100MEDIA")
    os.makedirs(cam, exist_ok=True)
    for i in nums:
        open(os.path.join(cam, f"100_{i:04d}.jpeg"), "w").close()
    folder = os.path.join(base, "小红书导出")
    os.makedirs(os.path.join(folder, "子目录"), exist_ok=True)
    for n in photos:
        with open(os.path.join(folder, n), "w", encoding="utf-8") as f:
            f.write("content:" + n)
    with open(os.path.join(folder, "子目录", "幻灯片 3.jpg"), "w", encoding="utf-8") as f:
        f.write("content:幻灯片 3.jpg")
    with open(os.path.join(folder, "说明.txt"), "w", encoding="utf-8") as f:
        f.write("not image")
    return cam, folder


def test_quick_import_yes():
    base = tempfile.mkdtemp()
    cam, folder = make_bundle(base, [20, 21, 28],
                              ["幻灯片 10.jpg", "幻灯片 1.jpg", "幻灯片 2.jpg"])
    os.environ["CAMERA_TEST_ROOT"] = os.path.join(base, "CAM") + os.sep
    install()
    done = m.quick_import([folder])
    restore()

    assert done is True, "应返回 True 表示已完成"
    assert asked and "将按名称排序导入" in asked[0], asked[0][:80]
    assert "已跳过 1 个非图片文件" in asked[0], "非图片应被跳过并在提示里说明"

    got = sorted(os.listdir(cam))
    expect = ["100_0029.jpeg", "100_0030.jpeg", "100_0031.jpeg", "100_0032.jpeg"]
    assert [x for x in got if x >= "100_0029.jpeg"] == expect, got

    # 内容对应：幻灯片 1 → 100_0029，幻灯片 2 → 0030，幻灯片 3(子目录) → 0031，幻灯片 10 → 0032
    with open(os.path.join(cam, "100_0029.jpeg"), encoding="utf-8") as f:
        assert f.read() == "content:幻灯片 1.jpg"
    with open(os.path.join(cam, "100_0031.jpeg"), encoding="utf-8") as f:
        assert f.read() == "content:幻灯片 3.jpg", "子目录文件应被递归收集"
    print("  [OK] 拖文件夹：递归收集、跳过非图片、按名称排序、接续编号 29~32")


def test_no_camera():
    base = tempfile.mkdtemp()
    folder = os.path.join(base, "pics"); os.makedirs(folder)
    open(os.path.join(folder, "a.jpg"), "w").close()
    os.environ["CAMERA_TEST_ROOT"] = os.path.join(base, "NOCAM") + os.sep
    install()
    done = m.quick_import([folder])
    restore()
    assert done is False, "没有相机时应返回 False，以便打开主界面"
    assert any("没有识别到相机存储卡" in x for x in asked), asked
    print("  [OK] 无相机：提示后回落到主界面")


def test_cancel():
    base = tempfile.mkdtemp()
    cam, folder = make_bundle(base, [5], ["a.jpg"])
    os.environ["CAMERA_TEST_ROOT"] = os.path.join(base, "CAM") + os.sep
    install(answer=False)
    done = m.quick_import([folder])
    restore()
    assert done is False
    assert sorted(os.listdir(cam)) == ["100_0005.jpeg"], "取消后不应写入任何文件"
    print("  [OK] 点取消：不写任何文件，回到主界面")


def test_skips_same_name():
    base = tempfile.mkdtemp()
    cam, folder = make_bundle(base, [28], ["a.jpg"])
    os.environ["CAMERA_TEST_ROOT"] = os.path.join(base, "CAM") + os.sep
    install()
    m.quick_import([folder])
    restore()
    assert os.path.isfile(os.path.join(cam, "100_0029.jpeg"))
    # 再拖一次同一批：编号接续到 0030，不会覆盖
    install()
    m.quick_import([folder])
    restore()
    assert os.path.isfile(os.path.join(cam, "100_0030.jpeg"))
    print("  [OK] 重复导入：编号继续接续，不覆盖旧文件")


if __name__ == "__main__":
    print("拖拽一键导入：")
    test_quick_import_yes()
    test_no_camera()
    test_cancel()
    test_skips_same_name()
    print("\n全部通过")
