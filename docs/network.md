# Network, VPN and Bluetooth

Join Wi‑Fi, set up a wired connection, connect a VPN, choose what the firewall
lets in and pair devices. Everything is in Settings; the menu bar has the
everyday part.

## Use it

### Join a Wi‑Fi network

![Settings, Wi‑Fi](images/settings-wifi.webp)

Choose Wi‑Fi in the menu bar or in Settings and press the network. If it needs a
password, a window asks for it, and asks again if it is wrong.

| Option | What it does |
|---|---|
| Wi‑Fi | Turns the card on and off. |
| Details… | [The settings](#change-a-connection) of the network you are on, and Forget This Network…. |
| Known Network | The networks in range that you joined before, with a check on the one in use. Their … menu connects, disconnects or forgets one. |
| Other Networks | The rest in range. Connect shows under the pointer and is also in the … menu. A lock marks the ones that need a password. |
| Other… | Joins a [hidden network](#join-a-hidden-network). |
| Ask to join networks | See [Be told about networks](#be-told-about-networks). |
| Personal Hotspot… | See [Share your connection](#share-your-connection). It shows while Wi‑Fi is on, if the card can do it. |
| Advanced… | The [networks you joined before](#forget-a-network). |

![The password of a Wi‑Fi network](images/settings-wifi-password.webp)

### Join a hidden network

![Join another network](images/settings-wifi-other.webp)

| Option | What it does |
|---|---|
| Network Name | The name, exactly as the network has it. |
| Security | None, WPA2/WPA3 Personal, WPA3 Personal, WPA2/WPA3 Enterprise or WEP. It starts at WPA2/WPA3 Personal. |
| Password | It does not show with None, nor with Enterprise, which has the fields below. |

### Sign in to a company or university network

![Join a network of a company](images/settings-wifi-enterprise.webp)

The same fields show when you join a WPA2/WPA3 Enterprise network, and in the
802.1X tab of a connection.

| Option | What it does |
|---|---|
| Authentication | PEAP, TTLS, TLS or PWD. The network's administrator says which; it starts at PEAP. |
| Inner Authentication | MSCHAPv2, PAP, CHAP or MD5. Only with PEAP and TTLS. |
| Username | Your name on that network. |
| Outer Identity | The name others can see while you sign in. Only with PEAP and TTLS, and optional. |
| User Certificate, Private Key | The files that identify you. Only with TLS. |
| Password, or Private Key Password with TLS | Optional. If you leave it empty and it is needed, a window asks for it. |
| Verify the Server | Checks that the network is the real one. It starts on, and PWD does not have it. When off, anyone could pass for the network and learn your password. |
| CA Certificate | The certificate the server is checked against. With None, the ones this computer trusts are used, and then Server Name is required. |
| Server Name | The name the server must have. |

### Forget a network

![The networks you joined before](images/settings-wifi-known.webp)

Forget This Network… asks first. Advanced… lists every network you joined, in
range or not. In the … menu of each, Details… opens its settings and Remove From
List forgets it without asking.

### Be told about networks

Known networks are joined by themselves. With none in range, Settings › Wi‑Fi ›
Ask to join networks decides what happens:

| Value | What happens |
|---|---|
| Off | Nothing. |
| Notify | A notification that opens Settings. It starts here. |
| Ask | A notification with a Connect button for the strongest network. |

### Share your connection

![Personal Hotspot](images/settings-wifi-hotspot.webp)

Settings › Wi‑Fi › Personal Hotspot… turns the Wi‑Fi card into a network of your
own. The card leaves the network it is on, so share a wired connection.

| Option | What it does |
|---|---|
| Network Name | What the others look for, of up to 32 characters. It starts as the name of this computer. |
| Password | From 8 to 63 characters. Leave it empty the next time to keep the one it has. |
| Turn On, Turn Off | Starts or stops the network. To change the name or the password, turn it off first. |

If a firewall runs, it must let the other devices ask for an address: see
[If something does not work](#if-something-does-not-work).

### Change a connection

![Settings, Network](images/settings-network.webp)

Settings › Network lists each connection with its state: first the connected
ones, then the [firewall](#choose-what-gets-in), Other Services and the VPNs.
Wi‑Fi and VPN open their own pane. Press any other to see its settings, in up to
five tabs. The Details… of a Wi‑Fi network and of a VPN open the same window; what
only some have, or lack, is said below. OK saves the changes and uses them at once.

**General**

![The General tab of a connection](images/settings-network-details.webp)

| Option | What it does |
|---|---|
| Connect Automatically, or Auto-Join on Wi‑Fi | Connects by itself when it can. |
| Low Data Mode | Tells apps that this connection is metered. Those that respect it put off updates and other background tasks. A VPN does not have it. |
| Send All Traffic Over VPN | Only for a VPN. When off, only what goes to the networks of the VPN uses it. |
| Copy Password | Only for Wi‑Fi. Copies the saved password. |
| Private Wi‑Fi Address | Only for Wi‑Fi. Off uses the card's own address, Fixed another one that is always the same on this network, and Rotating a new one each time. |

While it is connected, the tab ends with its IP addresses, router and MAC address.

![The General tab of a Wi‑Fi network](images/settings-wifi-details.webp)

**TCP/IP**

![The TCP/IP tab of a connection](images/settings-network-tcp-ip.webp)

| Option | What it does |
|---|---|
| Configure IPv4, Configure IPv6 | Where the address comes from; the values are in the next table. |
| IP address, Subnet mask or Prefix length, Router | You write them with Manually. Otherwise they show what the network gave. |
| DHCP client ID | A name some networks ask for. Only with Using DHCP, and optional. A VPN does not have it. |
| Renew DHCP Lease | Asks the network for an address again. Only with Using DHCP and while connected. A VPN does not have it. |

| Value | What it does |
|---|---|
| Using DHCP, or Automatically in IPv6 | The network gives the address. |
| Manually | You write it. |
| Link-Local Only | An address that works only with the computers on the same cable or network. |
| Shared to Other Computers | This computer gives addresses and its internet connection to the others. |
| Off | That kind of address is not used. |

**DNS**

![The DNS tab of a connection](images/settings-network-dns.webp)

| Option | What it does |
|---|---|
| DNS Servers | The servers that find the address of each name. Empty uses the ones the network gives, which show in grey. |
| Search Domains | What is added to a short name, so that `printer` finds `printer.example.com`. |

Separate several with commas.

**802.1X**

![The 802.1X tab of a connection](images/settings-network-802-1x.webp)

For wired networks where each computer signs in. Use 802.1X turns it on, and the
options are those of a
[company or university network](#sign-in-to-a-company-or-university-network).
Besides Ethernet, only a WPA2/WPA3 Enterprise network has this tab.

**Hardware**

![The Hardware tab of a connection](images/settings-network-hardware.webp)

| Option | What it does |
|---|---|
| MAC address, Interface, Speed | What identifies the card, and how fast its link is. |
| Use Another MAC Address | Shows a different one to the network. Only for Ethernet. |
| MTU | The largest packet it sends, in bytes, from 68 to 65535. Automatic suits almost every network. |

Only Ethernet and Wi‑Fi have this tab.

### Add, order and rename services

Right-click a service of Settings › Network that has its own profile, other than
Wi‑Fi:

| Option | What it does |
|---|---|
| Make Service Active, Make Service Inactive | Connects it now and from then on by itself, or disconnects it and stops that. |
| Rename Service… | Gives it another name. |
| Duplicate Service… | Makes a copy with the name you write, to keep another set of settings. |
| Delete Service… | Deletes its settings. It asks first. |

![Rename a service](images/settings-network-rename.webp)

The … button at the end of the pane has the rest:

| Option | What it does |
|---|---|
| Add Service… | A new set of settings for an Ethernet card. Write its Service Name and choose its Interface. |
| Set Service Order… | The arrows move each service. The first connected one carries your traffic. |
| Add VLAN… | A virtual network over an Ethernet card. It also needs its Tag, from 1 to 4094. |

![Add a service](images/settings-network-add.webp)

![Set the order of the services](images/settings-network-order.webp)

![Add a VLAN](images/settings-network-vlan.webp)

### Choose what gets in

![The firewall](images/settings-network-firewall.webp)

Settings › Network › Firewall decides what other computers can reach on this one.
Changing it asks for an administrator.

| Option | What it does |
|---|---|
| Firewall | Turns it on or off, now and when the computer starts. |
| Incoming Connections | The set of rules, which firewalld calls a zone, for the networks that have none of their own. Block All lets nothing in. |
| Allowed Services | What may come in with that set of rules. + adds one, such as SSH or KDE Connect, and the ✕ of a service blocks it. |
| Stealth Mode | This computer does not answer a ping. |

All but the switch show only while the firewall is on. It needs firewalld. With
another firewall, such as the one of NixOS or ufw, the window only says whether it
runs, and with none the row does not show.

### Connect a VPN

![Settings, VPN](images/settings-vpn.webp)

1. Choose Settings › VPN and press +.
2. Choose Import… for a `.conf` or `.ovpn` file, or choose a type and fill in the
   form.
3. Turn on its switch, here or in the menu bar.

The row shows its type, or how long it has been connected. Its … menu has these:

| Option | What it does |
|---|---|
| Edit Configuration… | Opens the form again. Types without a form do not have it. |
| Details… | The [settings of the connection](#change-a-connection): whether it connects by itself, whether all traffic goes through it, its addresses and its DNS servers. |
| Remove Configuration… | Deletes it. It asks first. |

![The General tab of a VPN](images/settings-vpn-details.webp)

A new VPN does not connect by itself until you turn on Connect Automatically in
its details. If the password is not saved, a window asks for it and can keep it in
your keyring.

About VPNs and Privacy… explains what a VPN hides and what it does not.

![About VPNs and Privacy](images/settings-vpn-about.webp)

### Fill in the form of a VPN

Who runs the VPN gives you these data. Every form starts with Display Name, the
name you see in the list. A password you leave empty is asked for when you connect;
when you edit, empty keeps the saved one.

**WireGuard**

![A WireGuard configuration](images/settings-vpn-wireguard.webp)

| Option | What it does |
|---|---|
| Private Key | The key of this computer: 44 characters that end with `=`. |
| Addresses | The addresses of this computer in the VPN, such as `10.0.0.2/24`. |
| DNS Servers | The ones to use while it is connected. Optional. |
| Listen Port, MTU | Automatic unless you were given one. |
| Public Key | The key of the server, which the form calls a peer. |
| Preshared Key | A second secret shared with that peer. Optional. |
| Endpoint | The address and port of the server, such as `vpn.example.com:51820`. |
| Allowed IPs | What goes through that peer. It starts as everything, `0.0.0.0/0, ::/0`. |
| Keepalive (Seconds) | How often it sends something so that a router does not close the tunnel. Optional. |
| Add Peer | Adds another server. With more than one, the ✕ of each removes it. |

**OpenVPN**

![An OpenVPN configuration](images/settings-vpn-openvpn.webp)

| Option | What it does |
|---|---|
| Server Address | The server. |
| Authentication | Username and Password, Certificate, or Password and Certificate. |
| Username, Password | With a password. |
| CA Certificate | The file that proves the server is the real one. |
| User Certificate, Private Key, Private Key Password | With a certificate. |
| Port | Optional. |
| Protocol | UDP or TCP. It starts at UDP. |

**IKEv2**

![An IKEv2 configuration](images/settings-vpn-ikev2.webp)

| Option | What it does |
|---|---|
| Server Address | The server. |
| Remote ID | The name the server must have, if it is not its address. |
| Authentication | Username and Password, Certificate, or Shared Secret. |
| Username | With a password or a shared secret. |
| Password | Your password, the shared secret or the one of the private key, as you chose above. |
| User Certificate, Private Key | With a certificate. |
| CA Certificate | The file that proves the server is the real one. Optional. |

**L2TP/IPsec**

![An L2TP configuration](images/settings-vpn-l2tp.webp)

It has Server Address, Username, Password and Shared Secret, the secret that
everyone who uses that server has.

**Cisco IPSec**

![A Cisco IPSec configuration](images/settings-vpn-cisco.webp)

It has Server Address, Username, Password, Group Name and Shared Secret, the
password of the group.

**OpenConnect**

![An OpenConnect configuration](images/settings-vpn-openconnect.webp)

| Option | What it does |
|---|---|
| Server Address | The server. |
| Protocol | Cisco AnyConnect, GlobalProtect, Fortinet, Pulse Connect Secure, Juniper Network Connect, F5 BIG-IP or Array Networks. |
| CA Certificate, User Certificate, Private Key | Files, all optional. |

It has no user name: a window asks for it when you connect.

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
a window shows it, asks for it, or asks whether both show the same one.

| Option | What it does |
|---|---|
| Bluetooth | Turns it on and off. While this pane is open, other devices can find this computer by the name below the switch. |
| My Devices | The ones already paired, with their state and, if they tell it, their battery. The ⓘ opens the details. |
| Nearby Devices | The ones you can pair. Connect shows under the pointer, and Cancel stops a pairing. |

![The details of a Bluetooth device](images/settings-bluetooth-device.webp)

| Option | What it does |
|---|---|
| Connect, Disconnect | Uses the device now, or lets it go. |
| Name | What this computer calls it. |
| Connect Automatically | The device connects by itself when it is near. |
| Address, Battery | What identifies it, and its charge if it tells it. |
| Forget This Device… | Removes it from your list. You will need to pair it again. |

Each device has the icon of its kind (headphones, phone, mouse, keyboard, game
controller…) from your icon theme, here and in the menu bar.

### If something does not work

| What you see | What to do |
|---|---|
| A pane says a service is missing | Install NetworkManager or BlueZ. |
| The + menu of VPN has only WireGuard | Install the NetworkManager plugin of the type you need, such as `networkmanager-openvpn`. On NixOS, Malaysia's module brings all but Cisco IPsec, whose plugin nixpkgs removed as insecure. |
| The switch of the firewall cannot be used | Install firewalld, or change your own firewall's configuration. |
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
- **Bursts** (`bus.rs`): a service can tell hundreds of changes at once. Up to
  4096 wait in line while Malaysia reads the new state. With a full line zbus also
  stops the answers, and the page would show nothing new for 25 seconds.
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
