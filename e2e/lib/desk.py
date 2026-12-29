#!/usr/bin/env python3
"""The desktop as a person uses it: real mouse, real keyboard, the whole screen. For everything that is not part of the page:
menus, dialogs, dropping files, dark mode. Needs e2e/requirements.txt.

    desk.py shot FILE                     picture of the screen
    desk.py front PID                     bring the app to the front
    desk.py keys mod+shift+l              press keys; "mod" is Cmd on the Mac, Ctrl elsewhere
    desk.py menu PID MENU ENTRY PICTURE   choose an entry of the native menu by its name (Mac), or by its letters: "e", "u"
    desk.py dialog PATH PICTURE           type a path into the open file dialog and confirm
    desk.py source PATH SECONDS           a small window from which PATH can be dragged
    desk.py drag X1 Y1 X2 Y2              drag with the left button
    desk.py dark 1|0                      dark or light appearance of the system
    desk.py size                          size of the screen
"""

import json
import os
import subprocess
import sys
import time

MAC, WIN = sys.platform == "darwin", sys.platform == "win32"


# Keyboard and mouse, one small set of functions per system.

if WIN:
    import ctypes

    USER = ctypes.windll.user32
    CODES = {"ctrl": 0x11, "shift": 0x10, "alt": 0x12, "enter": 0x0D, "esc": 0x1B}

    def code(key):
        return CODES.get(key) or USER.VkKeyScanW(ord(key)) & 0xFF

    def press(*together):
        for key in together:
            USER.keybd_event(code(key), 0, 0, 0)
            time.sleep(0.05)
        for key in reversed(together):
            USER.keybd_event(code(key), 0, 2, 0)
            time.sleep(0.05)

    def move(x, y):
        USER.SetCursorPos(round(x), round(y))
        USER.mouse_event(1, 0, 0, 0, 0)  # tells whoever listens for movements

    def button(down):
        USER.mouse_event(2 if down else 4, 0, 0, 0, 0)

elif MAC:

    def press(*together):
        *held, key = together
        special = {"enter": 36, "esc": 53}
        names = {"cmd": "command down", "shift": "shift down", "alt": "option down", "ctrl": "control down"}
        what = f"key code {special[key]}" if key in special else f'keystroke "{key}"'
        using = f" using {{{', '.join(names[h] for h in held)}}}" if held else ""
        osa(f'tell application "System Events" to {what}{using}')

    def pointer(kind, x, y):
        import Quartz

        event = Quartz.CGEventCreateMouseEvent(None, getattr(Quartz, kind), (x, y), Quartz.kCGMouseButtonLeft)
        Quartz.CGEventPost(Quartz.kCGHIDEventTap, event)

else:

    def xdotool(*words):
        subprocess.run(["xdotool", *(str(w) for w in words)], check=True)

    def press(*together):
        names = {"enter": "Return", "esc": "Escape"}
        xdotool("key", "+".join(names.get(k, k) for k in together))

    def move(x, y):
        xdotool("mousemove", round(x), round(y))

    def button(down):
        xdotool("mousedown" if down else "mouseup", 1)


def osa(source):
    done = subprocess.run(["osascript", "-e", source], capture_output=True, text=True, timeout=40)
    if done.returncode:
        sys.exit(f"osascript: {done.stderr.strip()}")
    return done.stdout


def shot(path):
    if MAC:
        subprocess.run(["screencapture", "-x", path], check=True)
    elif WIN:
        from PIL import ImageGrab

        ImageGrab.grab(all_screens=True).save(path)
    else:
        subprocess.run(["import", "-window", "root", path], check=True)


def keys(combination):
    press(*[("cmd" if MAC else "ctrl") if k == "mod" else k for k in combination.split("+")])


def write(text):
    if MAC:
        # Pasted, not typed: `keystroke` knows only what is on the keyboard of the system and writes "far" for "für".
        subprocess.run(["pbcopy"], input=text.encode(), env={**os.environ, "LC_CTYPE": "UTF-8"}, check=True)
        press("cmd", "v")
    elif WIN:
        command = ["powershell", "-NoProfile", "-Command", "Set-Clipboard -Value $env:TYPED"]
        subprocess.run(command, env={**os.environ, "TYPED": text}, check=True)
        press("ctrl", "v")
    else:
        # The GTK dialog opens its path field on the first "/". The rest is pasted: letters that are not on the keyboard
        # of the virtual screen get lost when they are typed.
        subprocess.run(["xclip", "-selection", "clipboard"], input=text[1:], text=True, check=True, stdout=subprocess.DEVNULL)
        xdotool("type", text[:1])
        time.sleep(0.6)
        press("ctrl", "v")


def menu(pid, title, entry, picture):
    if MAC:
        app = f'tell application "System Events" to tell (first process whose unix id is {pid})'
        osa(f'{app} to click menu bar item "{title}" of menu bar 1')
        time.sleep(0.5)
        shot(picture)
        osa(f'{app} to click menu item "{entry}" of menu 1 of menu bar item "{title}" of menu bar 1')
    else:
        press("alt", title)
        time.sleep(0.7)
        shot(picture)
        press(entry)


def entries(pid, title):
    """The names in a menu as the system shows them, one per line; only on the Mac, which adds entries of its own."""
    print(
        osa(f'''tell application "System Events" to tell (first process whose unix id is {pid})
            set found to name of every menu item of menu 1 of menu bar item "{title}" of menu bar 1
        end tell
        set AppleScript's text item delimiters to linefeed
        found as text''')
    )


def dialog(path, picture):
    if MAC:
        keys("mod+shift+g")
        time.sleep(1)
        write(path)
        time.sleep(0.8)
        press("enter")
        time.sleep(1)
        shot(picture)
        press("enter")
    elif WIN:
        write(path)
        time.sleep(0.6)
        shot(picture)
        press("enter")
        time.sleep(1.5)  # for a folder the first Enter walks into it, the second one chooses it
        if any(title == "#dialog" for _, _, title in windows()):
            press("enter")
    else:
        write(path)
        time.sleep(0.8)
        shot(picture)
        press("enter")


def source(path, seconds):
    if not (MAC or WIN):
        # Tk's drag source loses the drop on X11; GTK is what the file managers use. It needs the distribution's Python.
        script = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "linux", "dragsource.py")
        os.execv("/usr/bin/python3", ["/usr/bin/python3", script, path, seconds])
    import tkinter

    from tkinterdnd2 import COPY, DND_FILES, TkinterDnD

    root = TkinterDnD.Tk()
    root.title("drag source")
    root.geometry("150x90+0+40")
    root.attributes("-topmost", True)
    label = tkinter.Label(root, text="drag me", bg="#ffd54a", fg="black")
    label.pack(fill="both", expand=True)
    label.drag_source_register(1, DND_FILES)
    label.dnd_bind("<<DragInitCmd>>", lambda _event: (COPY, DND_FILES, (path,)))
    root.after(int(float(seconds) * 1000), root.destroy)
    root.wait_visibility(label)
    print("ready", flush=True)
    root.mainloop()


def drag(*places):
    x1, y1, x2, y2 = (float(p) for p in places)
    steps = [(x1 + (x2 - x1) * k / 40, y1 + (y2 - y1) * k / 40) for k in range(1, 41)]
    if MAC:
        pointer("kCGEventMouseMoved", x1, y1)
        time.sleep(0.3)
        pointer("kCGEventLeftMouseDown", x1, y1)
        time.sleep(0.3)
        for at in steps:  # "dragged", not "moved": nothing on the Mac follows a movement with the button down
            pointer("kCGEventLeftMouseDragged", *at)
            time.sleep(0.03)
        time.sleep(0.5)
        pointer("kCGEventLeftMouseUp", x2, y2)
        return
    move(x1, y1)
    time.sleep(0.4)
    button(True)
    time.sleep(0.4)
    for at in steps:
        move(*at)
        time.sleep(0.04)
    # Both programs talk to each other about each place; letting go before they have finished ends in nothing.
    for wiggle in (3, 0, 3, 0):
        move(x2 + wiggle, y2)
        time.sleep(0.25)
    time.sleep(0.5)
    button(False)


def windows():
    """Visible windows on Windows: handle, process, title; "#dialog" for a system dialog that belongs to an app."""
    user, found = USER, []

    @ctypes.WINFUNCTYPE(ctypes.c_bool, ctypes.c_void_p, ctypes.c_void_p)
    def each(handle, _):
        handle = ctypes.c_void_p(handle)
        if user.IsWindowVisible(handle):
            title, kind, process = (
                ctypes.create_unicode_buffer(300),
                ctypes.create_unicode_buffer(100),
                ctypes.c_ulong(),
            )
            user.GetWindowTextW(handle, title, 300)
            user.GetClassNameW(handle, kind, 100)
            user.GetWindowThreadProcessId(handle, ctypes.byref(process))
            if title.value:
                found.append((handle, process.value, "#dialog" if kind.value == "#32770" else title.value))
        return True

    user.EnumWindows(each, 0)
    return found


def front(pid):
    if MAC:
        osa(f'tell application "System Events" to set frontmost of (first process whose unix id is {pid}) to true')
    elif WIN:  # the runner's own console and messages of the system lie around there
        import psutil

        user = USER
        for handle, process, title in windows():
            name = psutil.Process(process).name().lower()
            if title == "#dialog" and process != int(pid):
                user.PostMessageW(handle, 0x10, 0, 0)
            elif name in ("windowsterminal.exe", "conhost.exe", "cmd.exe"):
                user.ShowWindow(handle, 6)
        time.sleep(1)
        for handle, process, _title in windows():
            if process == int(pid):
                press("alt")
                user.SetForegroundWindow(handle)
                press("esc")
    time.sleep(0.5)


def title(pid):
    """The title of the window as the system has it, as JSON: the console of Windows cannot write every sign."""
    if MAC:
        app = f'tell application "System Events" to tell (first process whose unix id is {pid})'
        found = [osa(f"{app} to get name of window 1").strip()]
    elif WIN:
        found = [name for _, process, name in windows() if process == int(pid)]
    else:
        search = ["xdotool", "search", "--onlyvisible", "--name", "Ailsa-Desk", "getwindowname", "%@"]
        found = subprocess.run(search, capture_output=True, text=True, timeout=40).stdout.splitlines()
    print(json.dumps(found))


def dark(on):
    on = on == "1"
    if MAC:
        osa(f'tell application "System Events" to tell appearance preferences to set dark mode to {str(on).lower()}')
    elif WIN:
        import winreg

        place = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"
        with winreg.CreateKey(winreg.HKEY_CURRENT_USER, place) as key:
            winreg.SetValueEx(key, "AppsUseLightTheme", 0, winreg.REG_DWORD, 0 if on else 1)
        USER.SendMessageTimeoutW(0xFFFF, 0x1A, 0, "ImmersiveColorSet", 2, 2000, None)
    else:
        scheme = "prefer-dark" if on else "default"
        subprocess.run(["gsettings", "set", "org.gnome.desktop.interface", "color-scheme", scheme], check=True)


def size():
    if MAC:
        import Quartz

        screen = Quartz.CGDisplayBounds(Quartz.CGMainDisplayID()).size
        print(json.dumps([screen.width, screen.height]))
    elif WIN:
        print(json.dumps([USER.GetSystemMetrics(0), USER.GetSystemMetrics(1)]))
    else:
        subprocess.run("xdotool getdisplaygeometry | sed 's/.*/[&]/; s/ /,/'", shell=True, check=True)


if __name__ == "__main__":
    commands = {f.__name__: f for f in (shot, front, keys, menu, entries, dialog, source, drag, title, dark, size)}
    commands[sys.argv[1]](*sys.argv[2:])
