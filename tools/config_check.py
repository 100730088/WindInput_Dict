"""验证 config.toml 的列名/列宽是否真的驱动了窗体。

用法：
    python config_check.py ..\\WindInput_Dict.exe

流程：用默认配置截一张，再把三列改成自定义列名/列宽（120/90/110）截一张，
两次都打印窗口尺寸，最后把配置还原。
"""

import ctypes
import os
import subprocess
import sys
import time

sys.path.insert(0, ".")
from shot_settings import find, shot  # noqa: E402

user32 = ctypes.windll.user32
user32.SetProcessDPIAware()

HERE = os.path.dirname(os.path.abspath(__file__))
EXE = os.path.abspath(sys.argv[1] if len(sys.argv) > 1 else "../WindInput_Dict.exe")
CFG = os.path.join(os.path.dirname(EXE), "config.toml")
OUT_DIR = os.path.dirname(EXE)


def launch():
    subprocess.run(["taskkill", "/F", "/IM", "WindInput_Dict.exe"], capture_output=True)
    time.sleep(0.5)
    subprocess.Popen([EXE, "--query", "w"], cwd=os.path.dirname(EXE))
    hwnd = None
    for _ in range(50):
        time.sleep(0.2)
        ws = find("WindInput_Dict")
        if ws:
            hwnd = ws[0][0]
            break
    time.sleep(1.0)
    return hwnd


def custom_config():
    text = open(CFG, encoding="utf-8").read()
    # 只改列名与列宽，其它原样保留。
    text = text.replace("column_name = '五笔86'", "column_name = '86版'")
    text = text.replace("column_name = '五笔98'", "column_name = '98版'")
    text = text.replace("column_name = '五笔新世纪'", "column_name = '新世纪'")
    text = text.replace("column_width = 100", "column_width = 100")  # 占位，逐段改见下
    # 按表分段替换列宽：86→120，98→90，06→110
    parts = text.split("[wubi98]")
    parts[0] = parts[0].replace("column_width = 100", "column_width = 120")
    rest = parts[1].split("[wubi06]")
    rest[0] = rest[0].replace("column_width = 100", "column_width = 90")
    rest[1] = rest[1].replace("column_width = 100", "column_width = 110")
    text = parts[0] + "[wubi98]" + rest[0] + "[wubi06]" + rest[1]
    open(CFG, "w", encoding="utf-8").write(text)


def main():
    backup = open(CFG, encoding="utf-8").read()
    try:
        hwnd = launch()
        p = os.path.join(OUT_DIR, "cfg_default.png")
        print("默认配置:", shot(hwnd, p))
        subprocess.run(["taskkill", "/F", "/IM", "WindInput_Dict.exe"], capture_output=True)

        custom_config()
        hwnd = launch()
        p = os.path.join(OUT_DIR, "cfg_custom.png")
        print("自定义列名/列宽:", shot(hwnd, p))
    finally:
        subprocess.run(["taskkill", "/F", "/IM", "WindInput_Dict.exe"], capture_output=True)
        open(CFG, "w", encoding="utf-8").write(backup)
        print("配置已还原")


if __name__ == "__main__":
    main()
