#!/usr/bin/env python3
"""Real mouse, keyboard and screen of the operating system. Works on the untouched release package of any app."""
import json, os, re, subprocess, sys, time

if sys.argv[1:2] != ["source"]:
    import pyautogui as g
    g.FAILSAFE = False
    g.PAUSE = 0.08

MAC, WIN = sys.platform == "darwin", sys.platform == "win32"


def osa(src):
    r = subprocess.run(["osascript", "-e", src], capture_output=True, text=True, timeout=40)
    if r.returncode:
        sys.exit(f"osascript: {r.stderr.strip()}")
    return r.stdout.strip()


def shot(path):
    if MAC:
        subprocess.run(["screencapture", "-x", path], check=True)
    elif WIN:
        from PIL import ImageGrab
        ImageGrab.grab(all_screens=True).save(path)
    else:
        subprocess.run(["import", "-window", "root", path], check=True)


def keys(combo):
    if MAC:  # synthetic modifier keys get lost on the way to the menu bar, System Events delivers them
        *mods, key = combo.split("+")
        names = {"mod": "command down", "shift": "shift down", "alt": "option down", "ctrl": "control down"}
        return osa(f'tell application "System Events" to keystroke "{key}" using {{{", ".join(names[m] for m in mods)}}}')
    g.hotkey(*[{"mod": "command" if MAC else "ctrl"}.get(k, k) for k in combo.split("+")], interval=0.05)


def write(text):
    if MAC:  # System Events types any character, independent of the keyboard layout
        osa(f'tell application "System Events" to keystroke {json.dumps(text)}')
    elif WIN:
        subprocess.run(["powershell", "-NoProfile", "-Command", "Set-Clipboard -Value $env:T"], env={**os.environ, "T": text}, check=True)
        g.hotkey("ctrl", "v")
    else:
        # The GTK dialog opens its path field on the first "/" and swallows what follows too fast.
        subprocess.run(["xdotool", "type", text[:1]], check=True); time.sleep(0.6)
        subprocess.run(["xdotool", "type", "--delay", "30", text[1:]], check=True)


def menu(pid, title, item, photo):
    """Open a menu, take a picture of it, choose the entry."""
    if MAC:
        base = f'tell application "System Events" to tell (first process whose unix id is {pid})'
        osa(f"{base}\nset frontmost to true\nend tell")
        osa(f'{base} to click menu bar item "{title}" of menu bar 1')
        time.sleep(0.5); shot(photo)
        osa(f'{base} to click menu item "{item}" of menu 1 of menu bar item "{title}" of menu bar 1')
    else:
        g.hotkey("alt", title[0].lower(), interval=0.05); time.sleep(0.7); shot(photo)
        g.press("up"); time.sleep(0.2); g.press("enter")  # the last entry


def dialog(path, photo):
    """Type a folder into the native dialog that is already open, and confirm it."""
    if MAC:
        keys("mod+shift+g"); time.sleep(1); write(path); time.sleep(0.8)
        g.press("enter"); time.sleep(1); shot(photo); g.press("enter")
    elif WIN:
        write(path); time.sleep(0.6); shot(photo); g.press("enter"); time.sleep(1.5)  # the first Enter walks into the folder, the second one chooses it
        g.press("enter"); time.sleep(0.8)
    else:
        write(path); time.sleep(0.8); shot(photo); g.press("enter")


def source(path, seconds):
    """A small window that offers a folder for dragging, as a file manager would."""
    if not (MAC or WIN):
        # Tk's drag source loses the drop on X11, GTK is what the file managers use. Needs the distribution's Python.
        os.execv("/usr/bin/python3", ["/usr/bin/python3", os.path.join(os.path.dirname(os.path.abspath(__file__)), "linux", "dragsource.py"), path, seconds])
    from tkinterdnd2 import COPY, DND_FILES, TkinterDnD
    root = TkinterDnD.Tk()
    root.title("drag source"); root.geometry("150x90+0+40"); root.attributes("-topmost", True)
    import tkinter as tk
    lab = tk.Label(root, text="drag me", bg="#ffd54a", fg="black"); lab.pack(fill="both", expand=True)
    lab.drag_source_register(1, DND_FILES)
    lab.dnd_bind("<<DragInitCmd>>", lambda e: (COPY, DND_FILES, (path,)))
    root.after(int(float(seconds) * 1000), root.destroy); root.mainloop()


def drag(x1, y1, x2, y2):
    x1, y1, x2, y2 = (float(v) for v in (x1, y1, x2, y2))
    if MAC:  # pyautogui sends "moved" instead of "dragged" while a button is down, and nothing on macOS drags on that
        import Quartz as Q
        def ev(kind, x, y):
            Q.CGEventPost(Q.kCGHIDEventTap, Q.CGEventCreateMouseEvent(None, kind, (x, y), Q.kCGMouseButtonLeft))
        ev(Q.kCGEventMouseMoved, x1, y1); time.sleep(0.3); ev(Q.kCGEventLeftMouseDown, x1, y1); time.sleep(0.3)
        for k in range(1, 41):
            ev(Q.kCGEventLeftMouseDragged, x1 + (x2 - x1) * k / 40, y1 + (y2 - y1) * k / 40); time.sleep(0.03)
        time.sleep(0.5); ev(Q.kCGEventLeftMouseUp, x2, y2)
        return
    g.moveTo(x1, y1); time.sleep(0.2); g.mouseDown(); time.sleep(0.2)
    for k in range(1, 31):
        g.moveTo(x1 + (x2 - x1) * k / 30, y1 + (y2 - y1) * k / 30, _pause=False); time.sleep(0.02)
    time.sleep(0.3); g.mouseUp()


def windows():
    """Visible top-level windows on Windows: handle, process id, title."""
    import ctypes
    u, out = ctypes.windll.user32, []
    @ctypes.WINFUNCTYPE(ctypes.c_bool, ctypes.c_void_p, ctypes.c_void_p)
    def each(h, _):
        if u.IsWindowVisible(ctypes.c_void_p(h)):
            t = ctypes.create_unicode_buffer(300); p = ctypes.c_ulong()
            u.GetWindowTextW(ctypes.c_void_p(h), t, 300); u.GetWindowThreadProcessId(ctypes.c_void_p(h), ctypes.byref(p))
            if t.value: out.append((h, p.value, t.value))
        return True
    u.EnumWindows(each, 0)
    return out


def front(pid):
    """Bring the app to the front. The Windows runner has its own console and two system messages lying around."""
    if WIN:
        import ctypes, psutil
        u = ctypes.windll.user32
        for h, p, title in windows():
            name = psutil.Process(p).name().lower()
            print(name, title, file=sys.stderr)
            if title in ("System Properties", "Performance Options"): u.PostMessageW(ctypes.c_void_p(h), 0x10, 0, 0)
            elif name in ("windowsterminal.exe", "conhost.exe", "cmd.exe"): u.ShowWindow(ctypes.c_void_p(h), 6)
        time.sleep(1)
        for h, p, title in windows():
            if p == int(pid): g.press("alt"); u.SetForegroundWindow(ctypes.c_void_p(h)); g.press("esc")
        time.sleep(0.5)
    elif MAC:
        osa(f'tell application "System Events" to set frontmost of (first process whose unix id is {pid}) to true')


def dark(on):
    on = on == "1"
    if MAC:
        osa(f'tell application "System Events" to tell appearance preferences to set dark mode to {"true" if on else "false"}')
    elif WIN:
        import ctypes, winreg
        k = winreg.CreateKey(winreg.HKEY_CURRENT_USER, r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize")
        winreg.SetValueEx(k, "AppsUseLightTheme", 0, winreg.REG_DWORD, 0 if on else 1)
        ctypes.windll.user32.SendMessageTimeoutW(0xFFFF, 0x1A, 0, "ImmersiveColorSet", 2, 2000, None)
    else:
        subprocess.run(["gsettings", "set", "org.gnome.desktop.interface", "color-scheme", "prefer-dark" if on else "default"], check=True)


def memory(name):
    """Resident memory of all processes whose path or name contains `name`, in MiB."""
    if MAC:  # asking for more than the resident size opens a password dialog
        ps = subprocess.run(["ps", "-axo", "rss=,comm="], capture_output=True, text=True, check=True).stdout.splitlines()
        out = [[os.path.basename(c), round(int(r) / 1024, 1), 0] for r, c in (p.strip().split(None, 1) for p in ps) if name.lower() in c.lower() or (name == "spike-tauri" and "com.apple.WebKit" in c)]
        return print(json.dumps({"processes": out, "rss": round(sum(o[1] for o in out), 1), "unique": None}))
    import psutil
    out = []
    for p in psutil.process_iter(["name", "exe", "memory_info", "cmdline"]):
        i = p.info; text = " ".join([i["name"] or "", i["exe"] or "", *(i["cmdline"] or [])[:1]])
        if name == "spike-tauri" and re.match("msedgewebview2|WebKit", i["name"] or ""): text = name
        if name.lower() in text.lower() and "python" not in (i["name"] or "").lower() and "node" not in (i["name"] or "").lower():
            m = i["memory_info"].rss
            try: m = p.memory_full_info().uss
            except Exception: pass
            if "--no-sandbox" in (i["cmdline"] or []): out.append(["runs without sandbox", 0, 0])
            out.append([i["name"], round(i["memory_info"].rss / 2**20, 1), round(m / 2**20, 1)])
    print(json.dumps({"processes": out, "rss": round(sum(o[1] for o in out), 1), "unique": round(sum(o[2] for o in out), 1)}))


if __name__ == "__main__":
    c, a = sys.argv[1], sys.argv[2:]
    if c == "move": g.moveTo(float(a[0]), float(a[1]))
    elif c == "click": g.click(float(a[0]), float(a[1]))
    elif c == "scroll": g.moveTo(float(a[0]), float(a[1])); [(g.scroll(int(a[2]), _pause=False), time.sleep(0.016)) for _ in range(int(a[3]))]
    elif c == "size": print(json.dumps(list(g.size())))
    else: {"shot": shot, "keys": keys, "write": write, "menu": menu, "dialog": dialog, "source": source, "drag": drag, "front": front, "dark": dark, "memory": memory}[c](*a)
