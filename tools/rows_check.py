"""验证 config.toml 的 view_rows：窗口高度、整行显示、滚轮/翻页幅度。

用法：
    python rows_check.py ..\\WindInput_Dict.exe <落盘目录> 3 6
第一个参数是 exe，第二个是截图前缀目录，后面是要依次测试的行数。
脚本会自动改 config.toml、重启程序、量窗口尺寸并截图，最后还原原配置。
"""
import ctypes
import os
import shutil
import subprocess
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from shot_settings import find, shot  # noqa: E402

user32 = ctypes.windll.user32
user32.SetProcessDPIAware()

ROW_PITCH = 63
CHROME_H = 65


def set_view_rows(cfg_path, rows):
    text = open(cfg_path, encoding="utf-8").read()
    out = []
    done = False
    for line in text.splitlines():
        if line.strip().startswith("view_rows"):
            out.append(f"view_rows = {rows}")
            done = True
        else:
            out.append(line)
    if not done:
        out.insert(0, f"view_rows = {rows}")
    open(cfg_path, "w", encoding="utf-8").write("\n".join(out) + "\n")


def launch(exe, rows):
    subprocess.run(["taskkill", "/F", "/IM", os.path.basename(exe)], capture_output=True)
    time.sleep(0.5)
    subprocess.Popen([exe, "--query", "w"], cwd=os.path.dirname(exe))
    for _ in range(60):
        time.sleep(0.2)
        ws = find("WindInput_Dict")
        if ws:
            time.sleep(0.9)
            return ws[0]
    return None


def row_edges(png):
    """沿窗口右侧空白列竖向扫描，返回每行的起始 y（内容/分隔线交界）。"""
    from PIL import Image

    im = Image.open(png).convert("RGB")
    w, h = im.size
    x = w - 24
    prev = None
    edges = []
    for y in range(h):
        c = im.getpixel((x, y))
        if c != prev:
            edges.append(y)
            prev = c
    return w, h, edges[1:]


def main():
    exe = os.path.abspath(sys.argv[1])
    prefix = sys.argv[2]
    rows_list = [int(v) for v in sys.argv[3:]] or [3]
    cfg = os.path.join(os.path.dirname(exe), "config.toml")
    backup = cfg + ".rows_bak"
    shutil.copyfile(cfg, backup)
    try:
        for rows in rows_list:
            set_view_rows(cfg, rows)
            win = launch(exe, rows)
            if not win:
                print(f"rows={rows}: 窗口没出来")
                continue
            hwnd, left, top, w, h = win
            out = f"{prefix}_rows{rows}.png"
            shot(hwnd, out)
            expect = CHROME_H + rows * ROW_PITCH
            print(f"rows={rows}: 窗口 {w}x{h}（应为 {expect}）{out}")
    finally:
        shutil.copyfile(backup, cfg)
        os.remove(backup)
        subprocess.run(["taskkill", "/F", "/IM", os.path.basename(exe)], capture_output=True)
    for rows in rows_list:
        png = f"{prefix}_rows{rows}.png"
        if os.path.exists(png):
            w, h, edges = row_edges(png)
            print(f"{png}: {w}x{h} 行边界 {edges}")


if __name__ == "__main__":
    main()
