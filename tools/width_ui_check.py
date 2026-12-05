"""验证设置窗口里改「列宽」能落盘并生效。

用法：python width_ui_check.py ..\\WindInput_Dict.exe

步骤：打开设置 → 真实鼠标点「五笔86」的列宽输入框 → Ctrl+A 改成 150 →
保存并重载 → 读 config.toml 确认 column_width = 150 → 重启后主窗变宽 50px。

注意：输入类交互必须用**真实**鼠标/键盘事件（SetCursorPos + mouse_event /
keybd_event），PostMessage 的假消息能点到按钮，但窗口没真前台时字符进不去输入框。
"""

import ctypes
import os
import subprocess
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from shot_settings import find, shot  # noqa: E402

u = ctypes.windll.user32
u.SetProcessDPIAware()

VK_CONTROL, VK_A = 0x11, 0x41
KEYEVENTF_KEYUP = 0x0002

HERE = os.path.dirname(os.path.abspath(__file__))
EXE = os.path.abspath(sys.argv[1] if len(sys.argv) > 1 else "../WindInput_Dict.exe")
OUT = os.path.dirname(EXE)
CFG = os.path.join(OUT, "config.toml")


def pclick(h, x, y):
    """向窗口投递客户区点击（菜单这类不需要真激活的用它方便）。"""
    lp = (y << 16) | x
    u.PostMessageW(h, 0x0200, 0, lp)
    u.PostMessageW(h, 0x0201, 1, lp)
    time.sleep(0.05)
    u.PostMessageW(h, 0x0202, 0, lp)
    time.sleep(0.3)


def mclick(left, top, x, y):
    """真实鼠标点击（屏幕坐标 = 窗口左上角 + 客户区坐标）。"""
    u.SetCursorPos(left + x, top + y)
    time.sleep(0.15)
    u.mouse_event(0x0002, 0, 0, 0, 0)
    time.sleep(0.06)
    u.mouse_event(0x0004, 0, 0, 0, 0)
    time.sleep(0.35)


def kd(vk, up=False):
    u.keybd_event(vk, 0, KEYEVENTF_KEYUP if up else 0, 0)
    time.sleep(0.03)


def type_digits(text):
    for ch in text:
        vk = ord(ch)  # '1'..'9' 的虚拟键码正好等于 ASCII
        kd(vk)
        kd(vk, up=True)
        time.sleep(0.06)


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


def main():
    backup = open(CFG, encoding="utf-8").read()
    try:
        hwnd = launch()
        print("主窗(改前):", shot(hwnd, os.path.join(OUT, "wui_before.png")))

        pclick(hwnd, 18, 17)
        time.sleep(0.6)
        pclick(hwnd, 55, 62)
        time.sleep(1.2)
        ws = find("码表与字根字体")
        if not ws:
            print("设置窗口没打开")
            return
        h2, l, t, w, h = ws[0]
        u.SetForegroundWindow(h2)
        time.sleep(0.4)

        # 点「五笔86」的列宽输入框（截图坐标 440,141），全选后改成 150
        mclick(l, t, 440, 141)
        kd(VK_CONTROL)
        kd(VK_A)
        kd(VK_A, up=True)
        kd(VK_CONTROL, up=True)
        time.sleep(0.2)
        type_digits("150")
        print("设置窗(输入后):", shot(h2, os.path.join(OUT, "wui_typed.png")))

        # 保存并重载（右下角按钮）
        mclick(l, t, w - 60, h - 26)
        time.sleep(1.6)

        text = open(CFG, encoding="utf-8").read()
        seg = text.split("[wubi86]")[1].split("[wubi98]")[0]
        print("落盘的 86 段:")
        print(seg.strip())

        hwnd = launch()
        print("主窗(改后，期望 +50):", shot(hwnd, os.path.join(OUT, "wui_after.png")))
    finally:
        subprocess.run(["taskkill", "/F", "/IM", "WindInput_Dict.exe"], capture_output=True)
        open(CFG, "w", encoding="utf-8").write(backup)
        print("配置已还原")


if __name__ == "__main__":
    main()
