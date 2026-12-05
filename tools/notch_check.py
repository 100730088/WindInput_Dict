"""验证「一格 = 一屏三行」：逐格滚，检查每次位移是否为 189px（3 行）。"""
import os
import subprocess
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from wheel_check import find_window, grab, wheel  # noqa: E402

import ctypes  # noqa: E402

user32 = ctypes.windll.user32
user32.SetProcessDPIAware()


def main():
    exe, query, prefix = sys.argv[1], sys.argv[2], sys.argv[3]
    exe = os.path.abspath(exe)
    subprocess.run(["taskkill", "/F", "/IM", "WindInput_Dict.exe"], capture_output=True)
    time.sleep(0.4)
    subprocess.Popen([exe, "--query", query], cwd=os.path.dirname(exe))
    hwnd = None
    for _ in range(40):
        time.sleep(0.25)
        hwnd, rect = find_window("WindInput_Dict")
        if hwnd:
            break
    if not hwnd:
        print("窗口没起来")
        return
    left, top, w, h, _ = rect
    cx, cy = left + w // 2, top + h - 90
    time.sleep(0.9)
    grab(rect, f"{prefix}_0.png")
    for i in range(1, 4):
        wheel(hwnd, cx, cy, 1)
        time.sleep(0.45)
        grab(rect, f"{prefix}_{i}.png")
    wheel(hwnd, cx, cy, 40)
    time.sleep(0.6)
    grab(rect, f"{prefix}_end.png")
    print("done")


if __name__ == "__main__":
    main()
