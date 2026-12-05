"""真机滚轮验证：原生滚轮多格连滚 + 停住后整行吸附。

用法：python wheel_check.py <exe路径> <查询词> <前缀>
"""
import ctypes
import subprocess
import sys
import time
from ctypes import wintypes

from PIL import Image

user32 = ctypes.windll.user32
gdi32 = ctypes.windll.gdi32

WM_MOUSEWHEEL = 0x020A

user32.SetProcessDPIAware()


class RECT(ctypes.Structure):
    _fields_ = [("left", ctypes.c_long), ("top", ctypes.c_long),
                ("right", ctypes.c_long), ("bottom", ctypes.c_long)]


class BITMAPINFOHEADER(ctypes.Structure):
    _fields_ = [
        ("biSize", wintypes.DWORD), ("biWidth", ctypes.c_long),
        ("biHeight", ctypes.c_long), ("biPlanes", wintypes.WORD),
        ("biBitCount", wintypes.WORD), ("biCompression", wintypes.DWORD),
        ("biSizeImage", wintypes.DWORD), ("biXPelsPerMeter", ctypes.c_long),
        ("biYPelsPerMeter", ctypes.c_long), ("biClrUsed", wintypes.DWORD),
        ("biClrImportant", wintypes.DWORD),
    ]


class BITMAPINFO(ctypes.Structure):
    _fields_ = [("bmiHeader", BITMAPINFOHEADER), ("bmiColors", wintypes.DWORD * 3)]


def find_window(title_part):
    found = []

    @ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)
    def cb(hwnd, _):
        if not user32.IsWindowVisible(hwnd):
            return True
        n = user32.GetWindowTextLengthW(hwnd)
        if n:
            buf = ctypes.create_unicode_buffer(n + 1)
            user32.GetWindowTextW(hwnd, buf, n + 1)
            if title_part in buf.value:
                r = RECT()
                user32.GetWindowRect(hwnd, ctypes.byref(r))
                found.append((hwnd, r.right - r.left, r.bottom - r.top, buf.value))
        return True

    user32.EnumWindows(cb, 0)
    if not found:
        return None, None
    found.sort(key=lambda t: t[1] * t[2], reverse=True)
    hwnd, w, h, title = found[0]
    r = RECT()
    user32.GetWindowRect(hwnd, ctypes.byref(r))
    return hwnd, (r.left, r.top, w, h, title)


def grab(rect, path):
    left, top, w, h = rect[0], rect[1], rect[2], rect[3]
    hdc = user32.GetDC(0)
    mdc = gdi32.CreateCompatibleDC(hdc)
    bmp = gdi32.CreateCompatibleBitmap(hdc, w, h)
    gdi32.SelectObject(mdc, bmp)
    gdi32.BitBlt(mdc, 0, 0, w, h, hdc, left, top, 0x00CC0020)
    bi = BITMAPINFO()
    bi.bmiHeader.biSize = ctypes.sizeof(BITMAPINFOHEADER)
    bi.bmiHeader.biWidth = w
    bi.bmiHeader.biHeight = -h
    bi.bmiHeader.biPlanes = 1
    bi.bmiHeader.biBitCount = 32
    bi.bmiHeader.biCompression = 0
    buf = ctypes.create_string_buffer(w * h * 4)
    gdi32.GetDIBits(mdc, bmp, 0, h, buf, ctypes.byref(bi), 0)
    Image.frombuffer("RGB", (w, h), buf, "raw", "BGRX", 0, 1).save(path)
    gdi32.DeleteObject(bmp)
    gdi32.DeleteDC(mdc)
    user32.ReleaseDC(0, hdc)


def wheel(hwnd, x, y, notches):
    """notches > 0 = 向下滚（内容下移），< 0 = 向上。"""
    user32.SetCursorPos(x, y)
    delta = -120 if notches > 0 else 120
    lp = ((y & 0xFFFF) << 16) | (x & 0xFFFF)
    wp = (delta & 0xFFFF) << 16
    for _ in range(abs(notches)):
        user32.PostMessageW(hwnd, WM_MOUSEWHEEL, wp, lp)
        time.sleep(0.03)


def main():
    import os
    exe, query, prefix = sys.argv[1], sys.argv[2], sys.argv[3]
    exe = os.path.abspath(exe)
    workdir = os.path.dirname(exe)
    print("exe:", exe, "| cwd:", workdir)
    subprocess.run(["taskkill", "/F", "/IM", "WindInput_Dict.exe"],
                   capture_output=True)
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
    left, top, w, h, title = rect
    print(f"窗口 {title} @ {left},{top} {w}x{h}")

    cx, cy = left + w // 2, top + h - 90
    time.sleep(0.8)
    grab(rect, f"{prefix}_0.png")

    wheel(hwnd, cx, cy, 5)
    time.sleep(0.5)
    grab(rect, f"{prefix}_5.png")

    wheel(hwnd, cx, cy, 2)
    time.sleep(0.5)
    grab(rect, f"{prefix}_7.png")

    wheel(hwnd, cx, cy, 30)
    time.sleep(0.6)
    grab(rect, f"{prefix}_bottom.png")

    wheel(hwnd, cx, cy, -1)
    time.sleep(0.5)
    grab(rect, f"{prefix}_up1.png")
    print("done")


if __name__ == "__main__":
    main()
