# At home on each system

What people expect of every app on their system, and whether Ailsa-Desk does it. Sources of the habits: the Human Interface Guidelines
of Apple and of GNOME, Microsoft's guidelines for Windows apps, and the KDE guidelines.

**yes** means seen in the installed app or shown by a test, with the place in the last column; **no** means it is known to be
different; **not checked** means that it may be built, but nobody has looked. Numbers are flows in `e2e/flows`, "parts" is
`desktop/test/parts.test.ts`. The test machines are macOS 26, Windows Server 2025 and Ubuntu 24.04 with a bare window manager. **Nobody
has gone through this list on an ordinary computer yet, nor on a real GNOME or KDE desktop**; that is why so much of the last
section is not checked.

## macOS

| Habit | State | Shown by, or what is different |
|---|---|---|
| Menu with the name of the app, beginning with About and Settings… | yes | parts; Services, Hide and Quit follow, not looked at |
| File, Edit, View, own menus, Window, Help, in this order | yes | parts, 02 |
| Undo says what it takes back; redo is ⇧⌘Z | yes | parts, 02 |
| Actions that cannot be used now are grey, not hidden | not checked | built that way |
| Full screen once in View, with the key of the system | yes | 02 reads the menu as the system shows it |
| ⌘, settings, ⌘W close, ⌘H hide, ⌘M minimise | not checked | entries are there; the keys were not pressed |
| Open Recent | not checked | entry is there (parts); nobody looked whether projects appear in it |
| One dialog for files and folders | yes | 02 |
| Double click on a project, a second one in the running app; icon of its own in the Finder | yes | 11 |
| Files dropped on the icon in the Dock | not checked | built like the double click |
| Appearance follows the system, light and dark | yes | 02 |
| Title bar names the document | yes | 02; with the icon of the file, which was only read back from the window, not clicked |
| Closing the last window leaves the app running | no | it ends, because there is one window and one project |
| Red button shows a dot while something is unsaved | yes | `desktop/test/title.test.ts`; for a project without a file, and when saving takes longer than three seconds or fails |
| Opens without a warning after a download | no | not signed by a developer yet, see [releasing.md](releasing.md) |
| VoiceOver, larger pointer, increased contrast | not checked | |

## Windows

| Habit | State | Shown by, or what is different |
|---|---|---|
| Menu bar in the window, every entry with a letter for Alt | yes | parts; Alt and letters used in 02 |
| Ctrl+Z and Ctrl+Y or Ctrl+Shift+Z | yes | Ctrl+Z and Ctrl+Shift+Z in 02; Ctrl+Y not pressed |
| Exit at the end of File | not checked | built that way |
| Separate ways to a folder and to files | yes | 02 |
| Installs without administrator, start menu, entry under *Installed apps*, removes everything | yes | `e2e/systems`; the folder with unsaved projects is kept on purpose |
| Double click on a project, a second one in the running app; icon of its own in the Explorer | yes | 11 |
| Explorer names the type of a project | not checked | given to the installer since 0.1.1; the picture of 11 shows it |
| Other endings (`.jdx`, `.zip`) only under *Open with* | not checked | registered by the installer; the menu was not looked at |
| Appearance follows the system, light and dark | yes | 02 |
| Window comes back where it was, also after a screen is gone | not checked | parts shows the calculation, nobody moved a window |
| Title bar names the document | yes | 02; an asterisk before the name while something is unsaved |
| Snap layouts, Alt+F4, several screens, 125 % to 200 % scaling | not checked | |
| Contrast themes | not checked | styles are there (`ui/src/contrast.css`) |
| Recent projects at the icon in the task bar | not checked | the app hands them over |
| Opens without a warning after a download | no | not signed yet; SmartScreen warns |
| Narrator, touch | not checked | |

## Linux: GNOME and KDE

| Habit | State | Shown by, or what is different |
|---|---|---|
| Entry in the menu of apps with name, icon, category | yes | installed by deb and rpm; how a desktop shows it was not looked at |
| Double click on a project, a second one in the running app | yes | 11, through `xdg-open`; needs `desktop-file-utils`, which desktops bring along |
| A project has an icon and a type name of its own | yes | 11 asks GTK, as file managers do; seen in PCManFM. Not with the AppImage, which installs nothing |
| Ctrl+Q quits, Ctrl+, settings, F1 help | not checked | keys are set, not pressed |
| Separate ways to a folder and to files | yes | 02, dialog of GTK |
| Appearance follows the system, light and dark | yes | 02, through the settings portal |
| Header bar instead of menu bar (GNOME) | no | ordinary title bar with a menu bar, the same as on Windows |
| Settings in a menu of their own (KDE) | no | in Help, as on Windows |
| Title bar names the document | yes | 02; an asterisk before the name while something is unsaved |
| Dialogs of KDE instead of GTK | not checked | |
| Wayland, fractional scaling, F10 for the menu | not checked | all tests ran under X11 |
| Orca, high contrast | not checked | |

## The same everywhere

| Habit | State | Shown by |
|---|---|---|
| Starts once; a second start hands its file to the running app | yes | 04, 11 |
| Everything works with the keyboard; focus is visible | see [interaction.md](interaction.md) | |
| Asks before it uses the network | yes | 09, and the record of the network in every flow |
| Ends in order when the window is closed | yes | 01 to 04 |
| Sleep, a disconnected drive, log-out with a project open | not checked | |
