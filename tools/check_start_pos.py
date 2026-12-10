"""验证启动无左上角闪现：高频采样窗口首次出现时的位置。

用法：python tools/check_start_pos.py [exe 路径] [cwd]
窗口从创建到摆位之间若可见，会先出现在左上角；这里以 20ms 间隔轮询，
记录窗口首次可见时的坐标，并判断是否落在屏幕中心区域。
"""
import ctypes
import subprocess
import sys
import time

sys.path.insert(0, r"D:/WorkBuddy/2026-12-04-17-21-52/WindInput_Dict/tools")
from shot_settings import find

u = ctypes.windll.user32
u.SetProcessDPIAware()

exe = sys.argv[1] if len(sys.argv) > 1 else r"D:/WorkBuddy/2026-12-04-17-21-52/WindInput_Dict/WindInput_Dict.exe"
cwd = sys.argv[2] if len(sys.argv) > 2 else r"D:/WorkBuddy/2026-12-04-17-21-52/WindInput_Dict"

sw, sh = u.GetSystemMetrics(0), u.GetSystemMetrics(1)
print("屏幕: %dx%d" % (sw, sh))

for n in ("WindInput_Dict.exe", "WindInput_Dict_egui.exe"):
    subprocess.run(["taskkill", "/F", "/IM", n], capture_output=True)
time.sleep(1)

p = subprocess.Popen([exe, "--query", "rq"], cwd=cwd)
first = None
t0 = time.time()
samples = []
try:
    while time.time() - t0 < 8:
        ws = find("WindInput_Dict")
        if ws:
            h, x, y, w, hgt = ws[0][:5]
            if first is None:
                first = (x, y, w, hgt, time.time() - t0)
            samples.append((round(time.time() - t0, 3), x, y))
            if time.time() - t0 > 1.5:
                break
        time.sleep(0.02)
finally:
    subprocess.run(["taskkill", "/F", "/IM", "WindInput_Dict.exe"], capture_output=True)
    subprocess.run(["taskkill", "/F", "/IM", "WindInput_Dict_egui.exe"], capture_output=True)

if not first:
    print("未捕获到窗口")
    sys.exit(1)

x, y, w, hgt, t = first
cx, cy = x + w / 2, y + hgt / 2
expect_cx, expect_cy = sw / 2, sh / 2 + sh * 0.10
print("首次可见: t=%.3fs  位置=(%d,%d) 尺寸=%dx%d" % (t, x, y, w, hgt))
print("窗口中心: (%.0f,%.0f)  期望中心: (%.0f,%.0f)" % (cx, cy, expect_cx, expect_cy))
print("偏移: dx=%.0f dy=%.0f" % (cx - expect_cx, cy - expect_cy))
print("采样前 6 帧:", samples[:6])

# 判定：首次可见时已在中心附近（容差 60px），且没有出现在左上角 (x<80,y<80)
ok = abs(cx - expect_cx) < 60 and abs(cy - expect_cy) < 60 and not (x < 80 and y < 80)
print("结论:", "通过 —— 首帧即在中心，无左上角闪现" if ok else "失败 —— 首帧位置不对")
sys.exit(0 if ok else 1)
