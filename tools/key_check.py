"""键盘翻页验证：Down 一行、PageDown 三行、Up 回退。"""
import ctypes
import subprocess
import sys
import time
from ctypes import wintypes

sys.path.insert(0, __file__.rsplit("\\", 1)[0])
from wheel_check import find_window, grab  # noqa: E402

user32 = ctypes.windll.user32
user32.SetProcessDPIAware()
WM_KEYDOWN, WM_KEYUP = 0x0100, 0x0101
VK_DOWN, VK_UP, VK_NEXT, VK_PRIOR = 0x28, 0x26, 0x22, 0x21


def key(hwnd, vk, times=1):
    for _ in range(times):
        user32.PostMessageW(hwnd, WM_KEYDOWN, vk, 0)
        time.sleep(0.02)
        user32.PostMessageW(hwnd, WM_KEYUP, vk, 0xC0000001)
        time.sleep(0.12)


def main():
    import os
    exe, query, prefix = sys.argv[1], sys.argv[2], sys.argv[3]
    exe = os.path.abspath(exe)
    workdir = os.path.dirname(exe)
    subprocess.run(["taskkill", "/F", "/IM", "WindInput_Dict.exe"], capture_output=True)
    time.sleep(0.4)
    subprocess.Popen([exe, "--query", query], cwd=workdir)
    hwnd = None
    for _ in range(40):
        time.sleep(0.25)
        hwnd, rect = find_window("WindInput_Dict")
        if hwnd:
            break
    if not hwnd:
        print("窗口没起来")
        return
    user32.SetForegroundWindow(hwnd)
    time.sleep(0.9)
    grab(rect, f"{prefix}_k0.png")

    key(hwnd, VK_DOWN, 1)
    time.sleep(0.5)
    grab(rect, f"{prefix}_kdown.png")

    key(hwnd, VK_NEXT, 1)
    time.sleep(0.5)
    grab(rect, f"{prefix}_kpgdn.png")

    key(hwnd, VK_UP, 1)
    time.sleep(0.5)
    grab(rect, f"{prefix}_kup.png")

    key(hwnd, VK_PRIOR, 1)
    time.sleep(0.5)
    grab(rect, f"{prefix}_kpgup.png")
    print("done")


main()
