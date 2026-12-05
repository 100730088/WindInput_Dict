"""打开设置窗口并抓图（PrintWindow，不依赖遮挡关系）。"""
import ctypes
import os
import subprocess
import sys
import time
from ctypes import wintypes

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from wheel_check import BITMAPINFO, BITMAPINFOHEADER  # noqa: E402

from PIL import Image  # noqa: E402

u = ctypes.windll.user32
g = ctypes.windll.gdi32
u.SetProcessDPIAware()


class R(ctypes.Structure):
    _fields_ = [("l", ctypes.c_long), ("t", ctypes.c_long),
                ("r", ctypes.c_long), ("b", ctypes.c_long)]


def find(title_part):
    out = []

    @ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)
    def cb(h, _):
        if not u.IsWindowVisible(h):
            return True
        n = u.GetWindowTextLengthW(h)
        if n:
            b = ctypes.create_unicode_buffer(n + 1)
            u.GetWindowTextW(h, b, n + 1)
            if title_part in b.value:
                r = R()
                u.GetWindowRect(h, ctypes.byref(r))
                out.append((h, r.l, r.t, r.r - r.l, r.b - r.t))
        return True

    u.EnumWindows(cb, 0)
    return out


def shot(hwnd, path):
    r = R()
    u.GetWindowRect(hwnd, ctypes.byref(r))
    w, h = r.r - r.l, r.b - r.t
    hdc = u.GetDC(0)
    mdc = g.CreateCompatibleDC(hdc)
    bmp = g.CreateCompatibleBitmap(hdc, w, h)
    g.SelectObject(mdc, bmp)
    u.PrintWindow(hwnd, mdc, 2)
    bi = BITMAPINFO()
    bi.bmiHeader.biSize = ctypes.sizeof(BITMAPINFOHEADER)
    bi.bmiHeader.biWidth = w
    bi.bmiHeader.biHeight = -h
    bi.bmiHeader.biPlanes = 1
    bi.bmiHeader.biBitCount = 32
    buf = ctypes.create_string_buffer(w * h * 4)
    g.GetDIBits(mdc, bmp, 0, h, buf, ctypes.byref(bi), 0)
    Image.frombuffer("RGB", (w, h), buf, "raw", "BGRX", 0, 1).save(path)
    g.DeleteObject(bmp)
    g.DeleteDC(mdc)
    u.ReleaseDC(0, hdc)
    return (w, h)


def click(hwnd, x, y):
    lp = (y << 16) | x
    u.PostMessageW(hwnd, 0x0200, 0, lp)
    u.PostMessageW(hwnd, 0x0201, 1, lp)
    time.sleep(0.04)
    u.PostMessageW(hwnd, 0x0202, 0, lp)


def main():
    exe = os.path.abspath(sys.argv[1])
    out = sys.argv[2]
    subprocess.run(["taskkill", "/F", "/IM", "WindInput_Dict.exe"], capture_output=True)
    time.sleep(0.5)
    subprocess.Popen([exe, "--query", "w"], cwd=os.path.dirname(exe))
    hwnd = None
    for _ in range(40):
        time.sleep(0.2)
        ws = find("WindInput_Dict")
        if ws:
            hwnd = ws[0][0]
            break
    if not hwnd:
        print("主窗没起来")
        return
    click(hwnd, 18, 17)
    time.sleep(0.7)
    click(hwnd, 55, 62)
    time.sleep(1.2)
    ws = find("码表与字根字体")
    if not ws:
        print("设置窗口没打开")
        return
    h2 = ws[0][0]
    print("settings size", shot(h2, out))


if __name__ == "__main__":
    main()
