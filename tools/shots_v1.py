"""给 v1.0 的 README 重新拍一组截图（存到 docs/）。"""
import ctypes
import subprocess
import sys
import time

from PIL import ImageGrab

sys.path.insert(0, r"D:/WorkBuddy/2026-12-04-17-21-52/WindInput_Dict/tools")
from shot_settings import find

u = ctypes.windll.user32
u.SetProcessDPIAware()
ROOT = r"D:/WorkBuddy/2026-12-04-17-21-52/WindInput_Dict"
EXE = ROOT + r"/WindInput_Dict.exe"
DOCS = ROOT + r"/docs"


def kill():
    for n in ("WindInput_Dict.exe", "WindInput_Dict_egui.exe"):
        subprocess.run(["taskkill", "/F", "/IM", n], capture_output=True)


def click(px, py, wait=1.2):
    u.SetCursorPos(px, py)
    time.sleep(0.15)
    u.mouse_event(2, 0, 0, 0, 0)
    time.sleep(0.06)
    u.mouse_event(4, 0, 0, 0, 0)
    time.sleep(wait)


def launch(query=""):
    subprocess.Popen([EXE, "--query", query], cwd=ROOT)
    for _ in range(90):
        time.sleep(0.25)
        ws = find("WindInput_Dict")
        if ws:
            hwnd, x, y, w, h = ws[0][:5]
            u.SetForegroundWindow(hwnd)
            time.sleep(1.3)
            return hwnd, x, y, w, h
    raise SystemExit("窗口没起来")


def shot(name, hwnd):
    ws = find("WindInput_Dict")
    h, x, y, w, hh = ws[0][:5]
    u.SetCursorPos(x + w // 2, y + hh + 70)
    time.sleep(0.5)
    ImageGrab.grab(bbox=(x, y, x + w, y + hh), all_screens=True).save(f"{DOCS}/{name}.png")
    print(name, w, hh)


def shot_win(title, name):
    ws = find(title)
    if not ws:
        print("找不到窗口:", title)
        return
    _, x, y, w, h = ws[0][:5]
    u.SetForegroundWindow(int(ws[0][0]))
    time.sleep(0.6)
    ImageGrab.grab(bbox=(x, y, x + w, y + h), all_screens=True).save(f"{DOCS}/{name}.png")
    print(name, w, h)


kill()
time.sleep(1.0)

# 1. 主窗口（编码查法）
hwnd, x, y, w, h = launch("rqyy")
shot("主窗口", hwnd)
u.SendMessageW(hwnd, 0x0010, 0, 0)
time.sleep(1.0)

# 2. 多字逐行展开
hwnd, x, y, w, h = launch("的是")
shot("多行示例", hwnd)
u.SendMessageW(hwnd, 0x0010, 0, 0)
time.sleep(1.0)

# 3. 菜单
hwnd, x, y, w, h = launch("工")
click(x + 26, y + 17, 1.0)
ImageGrab.grab(bbox=(x, y, x + 300, y + 230), all_screens=True).save(f"{DOCS}/菜单.png")
print("菜单.png")
click(x + 71, y + 88, 1.4)          # 界面设置
shot_win("界面设置", "界面设置")
u.SetForegroundWindow(hwnd)
time.sleep(0.4)
click(x + 26, y + 17, 1.0)
click(x + 71, y + 118, 1.6)         # 路径设置
shot_win("路径设置", "路径设置")
u.SetForegroundWindow(hwnd)
time.sleep(0.4)
click(x + 26, y + 17, 1.0)
click(x + 71, y + 156, 1.6)         # 帮助
shot_win("帮助", "帮助")

# 关掉所有窗口
for t in ("帮助", "路径设置", "界面设置"):
    ws = find(t)
    if ws:
        u.SendMessageW(int(ws[0][0]), 0x0010, 0, 0)
        time.sleep(0.8)
u.SendMessageW(hwnd, 0x0010, 0, 0)
time.sleep(0.5)
print("done")
