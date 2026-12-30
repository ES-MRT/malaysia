# Change Privacy & Security settings

See which apps may know where you are, use the camera or record the screen, and
take a permission back.

To open it, choose System Settings… in the system menu, then click Privacy &
Security in the sidebar.

![Settings, Privacy & Security](../images/settings-privacy.webp)

## Privacy

| Option | What it does |
|---|---|
| Location Services | Lets apps know roughly [where you are](#location-services). |
| Camera | The apps that have asked to use the camera. |
| Screen Recording | The apps that can record the screen again without asking. |
| Screenshots | The apps that have asked to take pictures of the screen. |
| Remote Control | The apps that can use the mouse and keyboard again without asking. |
| Run in Background | The apps that have asked to keep running without a window. |
| Notifications | The apps that have asked to notify you through the portal. How each one shows is in [Notifications](../notifications.md#choose-what-each-app-may-do). |
| Wallpaper Changes | The apps that have asked to change the wallpaper. |
| Accessibility | Which AI apps can click and type in other apps. It opens [Assistant](assistant.md). |
| Automation | Which apps AI apps can use. It opens the list of apps in Assistant. |

**These lists do not hold every app.** Only an app that asks through the desktop
portal is there, such as a Flatpak app. An app installed without a sandbox can
reach the same things without asking. If the permission store of
xdg-desktop-portal is not running, the rows from Camera to Wallpaper Changes do
not show.

### Location Services

![Settings, Location Services](../images/settings-privacy-location.webp)

The switch is off at first. Once it is on, the apps that have asked for your
location are listed below it, each with its own switch: an app gets the location
only after you turn it on. An app installed without a sandbox gets it whenever
Location Services is on. The switch does nothing without GeoClue, and the page
says so if it is missing.

### Take a permission back

1. Click the permission, such as Screen Recording.
2. Turn the app off, or click Remove. A removed app has to ask you again.

Screen Recording and Remote Control have a Remove button for each app. The rest
have a switch.

![Settings, Camera](../images/settings-privacy-camera.webp)

![Settings, Screen Recording](../images/settings-privacy-screen-recording.webp)

## Security

| Option | What it does |
|---|---|
| Disk Encryption | Says whether the startup disk is encrypted. It is decided when the system is installed. |
| Firewall | Says whether one is active, and opens Network. It shows only if the system has one. To change it, see [Choose what gets in](../network.md#choose-what-gets-in). |

## See also

- [Change Assistant settings](assistant.md)
- [Portals](../portals.md): how an app asks
- On a Mac: [Change Privacy & Security settings](https://support.apple.com/guide/mac-help/mchl211c911f/mac)
