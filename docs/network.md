# Network, VPN and Bluetooth

Join Wi‑Fi, set up a wired connection, connect a VPN, choose what the firewall
lets in and pair devices. Everything is in Settings; the menu bar has the
everyday part.

## Use it

### Join a Wi‑Fi network

![Settings, Wi‑Fi](images/settings-wifi.webp)

Choose Wi‑Fi in the menu bar or in Settings and press the network. If it needs a
password, a window asks for it, and asks again if it is wrong. Settings › Wi‑Fi
also joins hidden networks and those of a company or university, which need a
user name or a certificate.

In Settings, the … menu of a network joined before forgets it. Its Details, also
under Advanced › Known Networks, turn off joining by itself and copy its
password.

### Be told about networks

With no known network in range, Settings › Wi‑Fi › Ask to Join Networks decides
what happens: nothing, a notification that opens Settings, or one with a Connect
button for the strongest network.

### Share your connection

Settings › Wi‑Fi › Personal Hotspot turns the Wi‑Fi card into a network of your
own. Choose its name and password. The card leaves the network it is on, so share
a wired connection. If a firewall runs, it must let the other devices ask for an
address: see [If something does not work](#if-something-does-not-work).

### Change a connection

![Settings, Network](images/settings-network.webp)

Settings › Network lists each connection with its state. Press one to change its
address, DNS servers, search domains, 802.1X sign-in, hardware address or MTU.
Right-click it to rename, duplicate, deactivate or delete it.

The … button adds a service or a VLAN and sets the order: the first connected
service carries your traffic.

### Choose what gets in

Settings › Network › Firewall turns the firewall on and off, blocks every incoming
connection, hides this computer from ping and lists the services allowed in.
It needs firewalld. With another firewall, such as the one of NixOS or ufw, the
row only says whether it runs.

### Connect a VPN

![Settings, VPN](images/settings-vpn.webp)

1. Choose Settings › VPN and press +.
2. Import a `.conf` or `.ovpn` file, or choose a type and fill in the form.
3. Turn on its switch, here or in the menu bar.

The row shows how long it has been connected. Its details change it, connect it
by itself or delete it. If the password is not saved, a window asks for it and can
keep it in your keyring.

### Use the app of a VPN provider

Mullvad, NordVPN, Tailscale and others bring their own service, which makes the
tunnel. Turn it on and off in their app: Malaysia shows it as connected and
managed by another app, in Settings, the menu bar and Control Center, with a
button that opens the app if it has a window. There is no switch, because turning it off from here would take its addresses away while the
app still believes it is connected. Proton VPN makes a NetworkManager profile, so
it shows like one of your own.

On NixOS, turn on the app's own module, such as `services.mullvad-vpn`,
`services.nordvpn` or `services.tailscale`. Malaysia installs none of them.

Most providers also give a WireGuard or OpenVPN file. Imported, it works without
their app.

### Pair a Bluetooth device

![Settings, Bluetooth](images/settings-bluetooth.webp)

Settings › Bluetooth lists what is near; press Connect. If the device uses a code,
a window shows it, asks for it, or asks whether both show the same one. The
details of a paired device rename it, stop it from connecting by itself or
forget it. Each device has the icon of its kind (headphones, phone, mouse,
keyboard, game controller…) from your icon theme, here and in the menu bar.

### If something does not work

| What you see | What to do |
|---|---|
| A pane says a service is missing | Install NetworkManager or BlueZ. |
| The + menu of VPN has only WireGuard | Install the NetworkManager plugin of the type you need, such as `networkmanager-openvpn`. On NixOS, Malaysia's module brings all but Cisco IPsec, whose plugin nixpkgs removed as insecure. |
| The firewall row has no switch | Install firewalld, or change your own firewall's configuration. |
| Devices join your hotspot but get no address | Let DHCP (UDP 67) and DNS (53) in from the Wi‑Fi card. |

On a Mac: [Wi‑Fi settings](https://support.apple.com/guide/mac-help/mh11935/mac) and
[Connect a Bluetooth device](https://support.apple.com/guide/mac-help/blth1004/mac).

## How it is built

```mermaid
flowchart LR
  settings["malaysia-settings"] --> services["crate services"]
  menubar["malaysia-shell menubar"] --> services
  auth["malaysia-shell auth"] --> services
  services -->|"system bus"| nm["NetworkManager"]
  services -->|"system bus"| bluez["BlueZ"]
  services -->|"system bus"| firewalld
  nm -->|"asks for secrets"| auth
  bluez -->|"asks for codes"| auth
  auth -->|"stdin and stdout"| ask["malaysia-shell ask<br/>one window"]
  auth <-->|"session bus"| keyring["Secret Service"]
```

NetworkManager owns the profiles, so other tools see the same ones and Malaysia
keeps no copy.

- **Device icons** (`bluez.rs`): BlueZ names a device's kind with an icon name of
  the freedesktop specification; its `-symbolic` drawing comes from the icon
  theme in the text's color. A speaker, which BlueZ calls a sound card, has the
  speaker's, and a device of no known kind has Bluetooth's mark.
- **Services** (`nm.rs`): one per card plus one per extra profile, in the order
  of `route-metric`.
- **Profiles** (`nm_profile.rs`): a change reads the whole profile, edits
  it and writes it back, so a key Malaysia does not know stays. NetworkManager
  keeps the secrets when a change brings none; with a new one, the others go
  along.
- **VPN** (`vpn.rs`): the types offered are the plugins installed under
  `NetworkManager/VPN`. Import runs `nmcli connection import`. What to ask comes
  from the plugin's own dialog in its external mode. A WireGuard or `tun`
  interface whose profile has NetworkManager's external flag is another app's;
  `OTHER_APPS` in `nm.rs` gives its name and app by the interface.
- **Firewall** (`firewall.rs`): firewalld's default zone, now and saved. The switch
  starts and stops its systemd unit. Both ask polkit.

### Passwords

- They travel over D-Bus or a pipe, never as arguments, and are not logged.
- NetworkManager stores them, readable only by root, unless the profile leaves
  them to the person: then they go to the keyring, with the attributes
  nm-applet uses.
- `malaysia-shell auth` holds both agents. It registers when the service runs and
  again when it restarts, and never starts one.
- Only NetworkManager's own bus name gets a secret from the agent.
- While one of these windows shows, [AI apps](ai-tools.md#the-compositor) can
  neither read nor press anything.

### What NetworkManager does not do

- **A plugin VPN by itself:** NetworkManager connects only WireGuard alone.
  `auth` connects the others when the computer goes online; the choice is the
  profile's `user.data` key `org.malaysia.connect-automatically`.
- **Time connected:** it is not published, so the first time a VPN is seen
  connected is noted in `$XDG_RUNTIME_DIR/malaysia/vpn-<uuid>`.

### Not on Linux, or left out

| macOS | Why not here |
|---|---|
| Proxies | No app reads a proxy from Malaysia yet, and NetworkManager only applies one through pacrunner. |
| Limit IP Address Tracking | It is iCloud's relay. |
| Locations | NetworkManager has none; duplicate a service instead. |
| WINS | Samba keeps it, not the network. |
| Speed and duplex by hand | The card negotiates them. |

### Try it without a network

This serves a simulated NetworkManager, BlueZ, firewalld and systemd on a private
bus; the password of every network is `correct horse` and the PIN is `0000`:

```sh
cargo build -p services --example network
dbus-run-session -- sh -c 'DBUS_SYSTEM_BUS_ADDRESS=$DBUS_SESSION_BUS_ADDRESS target/debug/examples/network check'
```

Without `check` it only serves, for Settings and the menu bar to use.
