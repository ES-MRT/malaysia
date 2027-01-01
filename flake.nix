{
  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
  inputs.barrierkit = {
    url = "github:ES-MRT/barrierkit/fbe4459b2bc27502e85d35725936f077686430ce";
    inputs.nixpkgs.follows = "nixpkgs";
    inputs.crane.follows = "crane";
  };
  inputs.crane.url = "github:ipetkov/crane";
  inputs.libadwaita = {
    url = "github:ES-MRT/libadwaita/682d5bc41aba73185d85bbff5864a3d16f9b03eb";
    flake = false;
  };
  inputs.fushi = {
    url = "github:ES-MRT/fushi/41a6263b4ee2232dd621416180e4a6ff0757befc";
    inputs.nixpkgs.follows = "nixpkgs";
    inputs.crane.follows = "crane";
  };
  inputs.ferricast = {
    url = "github:SergioRibera/ferricast/55f463eb17a37b43687d710e0bee3115ce5f4baa";
    inputs.nixpkgs.follows = "nixpkgs";
    inputs.crane.follows = "crane";
  };
  inputs.malaysia-icon-theme = {
    url = "github:ES-MRT/malaysia-icon-theme/78f6d7024fd82f5760cb918c79301271902838ed";
    flake = false;
  };

  outputs =
    {
      self,
      nixpkgs,
      barrierkit,
      crane,
      libadwaita,
      fushi,
      ferricast,
      malaysia-icon-theme,
    }:
    let
      forAllSystems = nixpkgs.lib.genAttrs [
        "aarch64-linux"
        "x86_64-linux"
      ];
      libadwaitaFork =
        pkgs:
        pkgs.libadwaita.overrideAttrs (old: {
          src = libadwaita;
          nativeBuildInputs = old.nativeBuildInputs ++ [ pkgs.wayland-scanner ];
          buildInputs = old.buildInputs ++ [ pkgs.wayland ];
          doCheck = false;
        });
      iconTheme =
        pkgs:
        pkgs.stdenvNoCC.mkDerivation {
          pname = "malaysia-icon-theme";
          version = "0.1.0";
          src = malaysia-icon-theme;
          nativeBuildInputs = with pkgs; [
            gtk4
            meson
            ninja
          ];
        };
      appmenuGtkModule =
        pkgs:
        pkgs.stdenv.mkDerivation {
          pname = "appmenu-gtk-module";
          inherit (pkgs.appmenu-glib-translator) version src;
          sourceRoot = "source/subprojects/appmenu-gtk-module";
          patches = [ ./nix/appmenu-gtk-module-wayland-realize.patch ];
          postPatch = ''
            substituteInPlace src/gtk-3.0/meson.build \
              --replace-fail "gtk3.get_variable(pkgconfig:'libdir')" "get_option('prefix'), get_option('libdir')"
          '';
          nativeBuildInputs = with pkgs; [
            glib
            meson
            ninja
            pkg-config
          ];
          buildInputs = [ pkgs.gtk3 ];
          mesonFlags = [ "-Dgtk=3" ];
          postFixup = ''
            glib-compile-schemas $out/share/gsettings-schemas/$name/glib-2.0/schemas
          '';
        };
      xwaylandSatellite =
        pkgs:
        pkgs.xwayland-satellite.overrideAttrs {
          patches = [ ./nix/xwayland-satellite-window-geometry.patch ];
        };
      gvfs =
        pkgs:
        pkgs.gnome.gvfs.overrideAttrs (old: {
          patches = (old.patches or [ ]) ++ [ ./nix/gvfs-onedrive-remove-item.patch ];
        });
      qtPlatformTheme =
        qt:
        qt.qtbase.stdenv.mkDerivation {
          pname = "malaysia-qt-platformtheme";
          version = qt.qtbase.version;
          src = ./data/qt-platformtheme;
          nativeBuildInputs = [ qt.qmake ];
          buildInputs = [ qt.qtbase ];
          dontWrapQtApps = true;
          installPhase = ''
            install -Dm755 libmalaysia.so -t $out/${qt.qtbase.qtPluginPrefix}/platformthemes
          '';
        };
    in
    {
      packages = forAllSystems (
        system:
        let
          pkgs = nixpkgs.legacyPackages.${system};
          craneLib = crane.mkLib pkgs;
          commonArgs = {
            pname = "malaysia-compositor";
            version = "0.1.0";
            src = pkgs.lib.fileset.toSource {
              root = ./.;
              fileset = pkgs.lib.fileset.unions [
                ./Cargo.toml
                ./Cargo.lock
                ./crates
                ./LICENSE
                ./NOTICE
                ./data
                ./protocols
              ];
            };
            strictDeps = true;
            doCheck = false;
            NIX_OUTPATH_USED_AS_RANDOM_SEED = "malaysia-compositor";
            nativeBuildInputs = [
              pkgs.pkg-config
              pkgs.rustPlatform.bindgenHook
            ];
            SKIA_BINARIES_URL = "file://${barrierkit.packages.${system}.skia-binaries}/skia-binaries.tar.gz";
            buildInputs = with pkgs; [
              fontconfig
              freetype
              libxcrypt
              libxkbcommon
              libgbm
              libglvnd
              libheif
              libinput
              libva
              pam
              seatd
              udev
              wayland
            ];
            RUSTFLAGS = map (arg: "-C link-arg=${arg}") [
              "-Wl,--push-state,--no-as-needed"
              "-lEGL"
              "-lwayland-client"
              "-Wl,--pop-state"
            ];
          };
        in
        {
          libadwaita = libadwaitaFork pkgs;
          icon-theme = iconTheme pkgs;
          appmenu-gtk-module = appmenuGtkModule pkgs;
          qt6-platformtheme = qtPlatformTheme pkgs.qt6;
          qt5-platformtheme = qtPlatformTheme pkgs.libsForQt5;
          dictation = craneLib.buildPackage {
            inherit (commonArgs) version src strictDeps doCheck;
            pname = "malaysia-dictation";
            cargoExtraArgs = "--locked --package dictation --features engine";
            nativeBuildInputs = [ pkgs.rustPlatform.bindgenHook ];
            buildInputs = [ pkgs.sherpa-onnx ];
          };
          default = craneLib.buildPackage (commonArgs // {
            cargoExtraArgs = "--locked --workspace --exclude gamepad-lab --exclude keyboard-lab --exclude mouse-lab";
            cargoArtifacts = craneLib.buildDepsOnly (commonArgs // {
              buildPhaseCargoCommand = "cargoWithProfile build --locked";
            });
            postInstall = ''
              install -Dm644 crates/compositor/org.malaysia.Expansion.desktop -t $out/share/applications
              install -Dm644 crates/shell/org.malaysia.Apps.desktop crates/shell/org.malaysia.About.desktop crates/shell/org.malaysia.AccessibilityShortcuts.desktop crates/shell/org.malaysia.ForceQuit.desktop crates/shell/org.malaysia.Haibara.desktop crates/shell/org.malaysia.Print.desktop crates/shell/org.malaysia.PrintCenter.desktop crates/shell/org.malaysia.Restore.desktop crates/shell/org.malaysia.Screenshot.desktop crates/shell/org.malaysia.Shell.desktop crates/shell/org.malaysia.StageManager.desktop crates/shell/org.malaysia.System.desktop crates/settings/org.malaysia.Settings.desktop crates/tools/org.malaysia.Accessibility.desktop -t $out/share/applications
              cp -r data/icons $out/share/icons
              install -Dm644 data/pixmaps/faces/* -t $out/share/pixmaps/faces
              install -Dm644 data/wallpapers/* -t $out/share/wallpapers
              install -Dm644 data/portal/malaysia.portal data/portal/malaysia-compositor.portal data/portal/malaysia-prefsd.portal data/portal/malaysia-print.portal -t $out/share/xdg-desktop-portal/portals
              install -Dm644 data/portal/malaysia-portals.conf -t $out/share/xdg-desktop-portal
              install -Dm644 data/dbus-1/services/* -t $out/share/dbus-1/services
              install -Dm644 data/tool-providers/* -t $out/share/malaysia/tool-providers
              install -Dm644 data/surround/* -t $out/share/malaysia/surround
              install -Dm644 data/characters/* -t $out/share/malaysia/characters
              install -Dm644 data/systemd/user/* -t $out/lib/systemd/user
              install -Dm644 data/systemd/system/* -t $out/lib/systemd/system
              install -Dm644 data/udev/* -t $out/lib/udev/rules.d
              substituteInPlace $out/lib/udev/rules.d/70-malaysia-{gamepads,touch-bar}.rules --subst-var-by chmod ${pkgs.coreutils}/bin/chmod
              install -Dm644 data/greetd/* -t $out/share/malaysia
              install -Dm644 data/pam.d/* -t $out/lib/pam.d
              install -Dm644 data/polkit-1/rules.d/* -t $out/share/polkit-1/rules.d
              install -Dm644 data/sysusers.d/* -t $out/lib/sysusers.d
              install -Dm644 data/tmpfiles.d/* -t $out/lib/tmpfiles.d
              substituteInPlace $out/share/dbus-1/services/* $out/lib/systemd/user/*.service $out/lib/systemd/system/* $out/share/malaysia/first-account.toml \
                --subst-var-by bindir $out/bin \
                --subst-var-by libexecdir $out/libexec \
                --subst-var-by datadir $out/share
              install -Dm755 data/session/malaysia-session -t $out/bin
              install -Dm755 data/session/malaysia-first-account -t $out/libexec
              install -Dm644 data/session/gtk-4.0/settings.ini -t $out/share/malaysia/config/gtk-4.0
              install -Dm644 data/wayland-sessions/malaysia.desktop -t $out/share/wayland-sessions
              install -Dm644 LICENSE NOTICE -t $out/share/licenses/malaysia
            '';
            passthru.providedSessions = [ "malaysia" ];
            postFixup = ''
              patchelf --add-rpath ${pkgs.vulkan-loader}/lib $out/bin/malaysia-wallpaper $out/bin/malaysia-shell $out/bin/malaysia-settings
              patchelf --add-rpath ${pkgs.libglvnd}/lib:${pkgs.gnome-online-accounts}/lib $out/bin/malaysia-settings
            '';
          });
        }
      );

      nixosModules.default =
        { config, lib, pkgs, ... }:
        let
          cfg = config.programs.malaysia;
          package = self.packages.${pkgs.stdenv.hostPlatform.system}.default;
          malaysia =
            if cfg.fushi.package == null then
              package
            else
              package.overrideAttrs (old: {
                postInstall = old.postInstall + ''
                  ln -s ${cfg.fushi.package}/bin/fushi $out/bin/fushi
                '';
              });
          fushiPackages = lib.optional (cfg.fushi.package != null) cfg.fushi.package;
          appmenu = appmenuGtkModule pkgs;
          optionalPackage =
            default:
            lib.mkOption {
              type = lib.types.nullOr lib.types.package;
              inherit default;
            };
        in
        {
          imports = [ ferricast.nixosModules.default ];
          options.programs.malaysia = {
            enable = lib.mkEnableOption "the Malaysia desktop session";
            fushi.package = optionalPackage fushi.packages.${pkgs.stdenv.hostPlatform.system}.default;
            iconTheme.package = optionalPackage (iconTheme pkgs);
            dictation.package = optionalPackage self.packages.${pkgs.stdenv.hostPlatform.system}.dictation;
            firstAccount.enable = lib.mkEnableOption "creating the first account when the computer starts with none" // {
              default = config.users.mutableUsers;
              defaultText = lib.literalExpression "config.users.mutableUsers";
            };
          };
          config = lib.mkIf cfg.enable {
            services.displayManager.sessionPackages = [ malaysia ];
            environment.systemPackages = [
              malaysia
              pkgs.foot
              (xwaylandSatellite pkgs)
              pkgs.pulseaudio
              pkgs.bubblewrap
              pkgs.adwaita-icon-theme
              pkgs.kdePackages.breeze-icons
              pkgs.nixos-icons
              appmenu
              (qtPlatformTheme pkgs.qt6)
              (qtPlatformTheme pkgs.libsForQt5)
            ]
            ++ fushiPackages
            ++ lib.optional (cfg.iconTheme.package != null) cfg.iconTheme.package
            ++ lib.optional (cfg.dictation.package != null) cfg.dictation.package;
            environment.pathsToLink = [
              "/share/malaysia"
              "/share/wallpapers"
            ];
            services.dbus.packages = [ malaysia ] ++ fushiPackages;
            systemd.packages = [ malaysia ] ++ fushiPackages;
            services.udev.packages = [ malaysia ];
            boot.kernelModules = [ "i2c-dev" ];
            xdg.mime.defaultApplications = lib.mkIf (cfg.fushi.package != null) {
              "inode/directory" = "org.malaysia.Fushi.desktop";
            };
            xdg.portal = {
              enable = true;
              extraPortals = [
                malaysia
                pkgs.xdg-desktop-portal-gtk
              ]
              ++ fushiPackages;
              configPackages = [ malaysia ];
            };
            system.replaceDependencies.replacements = [
              {
                oldDependency = pkgs.libadwaita;
                newDependency = libadwaitaFork pkgs;
              }
            ];
            services.gnome.at-spi2-core.enable = true;
            services.pipewire = lib.mkIf (!config.services.pulseaudio.enable) {
              enable = lib.mkDefault true;
              pulse.enable = lib.mkDefault true;
            };
            services.gnome.gnome-online-accounts.enable = lib.mkDefault true;
            services.gnome.gnome-keyring.enable = lib.mkDefault true;
            networking.networkmanager.plugins = [
              pkgs.networkmanager-openvpn
              pkgs.networkmanager-strongswan
              pkgs.networkmanager-l2tp
              pkgs.networkmanager-openconnect
            ];
            services.gvfs = {
              enable = lib.mkDefault true;
              package = lib.mkDefault (gvfs pkgs);
            };
            services.usbmuxd.enable = lib.mkDefault true;
            programs.gamemode.enable = lib.mkDefault true;
            services.ratbagd.enable = lib.mkDefault true;
            services.ferricast.enable = lib.mkDefault true;
            systemd.user.services.ferricast-service = lib.mkIf config.services.ferricast.enable {
              wantedBy = lib.mkForce [ ];
            };
            environment.etc."ferricast/settings.toml".text = lib.mkDefault ''
              [general]
              start_receiver = false
            '';
            services.upower.enable = lib.mkDefault true;
            services.power-profiles-daemon.enable = lib.mkDefault (!config.services.tlp.enable);
            security.polkit.enable = true;
            services.printing.enable = lib.mkDefault true;
            services.avahi = {
              enable = lib.mkDefault true;
              nssmdns4 = lib.mkDefault true;
            };
            services.geoclue2 = {
              enable = lib.mkDefault true;
              enableDemoAgent = lib.mkDefault false;
              whitelistedAgents = [
                "org.malaysia.Preferences"
                "gnome-shell"
                "io.elementary.desktop.agent-geoclue2"
              ];
            };
            assertions = [
              {
                assertion = lib.versionAtLeast config.security.polkit.package.version "127";
                message = "Malaysia's polkit agent needs polkit 127 or later, which serves /run/polkit/agent-helper.socket.";
              }
              {
                assertion = cfg.firstAccount.enable -> config.users.mutableUsers;
                message = "programs.malaysia.firstAccount.enable needs users.mutableUsers, as NixOS creates no account while it runs without it.";
              }
            ];
            warnings = lib.optional (!config.users.mutableUsers && !lib.any (user: user.isNormalUser) (lib.attrValues config.users.users)) ''
              Malaysia is enabled, no normal account is declared and users.mutableUsers is false.
              No account can be created when the computer starts. Declare one:

                users.users.ana = {
                  isNormalUser = true;
                  extraGroups = [ "wheel" ];
                  hashedPasswordFile = "/path/to/the/file";
                };
            '';
            users.users.malaysia-setup = lib.mkIf cfg.firstAccount.enable {
              isSystemUser = true;
              group = "malaysia-setup";
              home = "/var/lib/malaysia-setup";
            };
            users.groups.malaysia-setup = lib.mkIf cfg.firstAccount.enable { };
            systemd.tmpfiles.packages = lib.optional cfg.firstAccount.enable malaysia;
            systemd.services.malaysia-first-account = {
              wantedBy = lib.optional cfg.firstAccount.enable "multi-user.target";
              path = [ pkgs.greetd ] ++ lib.optional config.boot.plymouth.enable config.boot.plymouth.package;
              restartIfChanged = false;
              unitConfig.ConditionPathExists = "!/run/nixos/start-list";
            };
            environment.etc."pam.d/malaysia-first-account".source = "${malaysia}/lib/pam.d/malaysia-first-account";
            services.accounts-daemon.enable = true;
            security.pam.services.malaysia-lock.fprintAuth = lib.mkDefault false;
            environment.sessionVariables = {
              NIXOS_OZONE_WL = "1";
              XKB_CONFIG_ROOT = lib.mkDefault config.services.xserver.xkb.dir;
              GTK_MODULES = [ "appmenu-gtk-module" ];
              XDG_DATA_DIRS = [ (pkgs.glib.getSchemaDataDirPath appmenu) ];
              LD_LIBRARY_PATH = [ "${pkgs.libdbusmenu}/lib" ];
            };
            qt.enable = true;
            hardware.graphics.enable = true;
            fonts.packages = [ pkgs.adwaita-fonts ];
            fonts.fontconfig.defaultFonts.sansSerif = [ "Adwaita Sans" ];
          };
        };

      checks = forAllSystems (
        system:
        let
          pkgs = nixpkgs.legacyPackages.${system};
          machineConfig =
            { lib, ... }:
            {
              users.users.alice = {
                isNormalUser = true;
                uid = 1000;
              };
              services.getty.autologinUser = "alice";
              programs.bash.loginShellInit = ''
                if [ "$(tty)" = /dev/tty1 ]; then
                  NO_COLOR=1 malaysia-compositor >/tmp/malaysia.log 2>&1; echo $? >/tmp/exit
                fi
              '';
              hardware.graphics.enable = true;
              hardware.uinput.enable = true;
              security.polkit.enable = true;
              fonts.enableDefaultPackages = true;
              environment.systemPackages = [
                self.packages.${system}.default
                pkgs.foot
                pkgs.mousepad
              ];
              virtualisation.qemu.options = [
                "-vga none"
                "-device virtio-gpu-pci"
                "-device virtio-mouse-pci"
              ];
              virtualisation.memorySize = 2048;
              virtualisation.useNixStoreImage = true;
              virtualisation.writableStore = false;
              virtualisation.sharedDirectories = lib.mkForce { };
            };
          hidpiEdid = pkgs.runCommand "hidpi-edid" { } ''
            mkdir -p $out/lib/firmware/edid
            ${pkgs.qemu_test}/bin/qemu-edid -x 1600 -y 900 -d 225 -o $out/lib/firmware/edid/hidpi.bin
          '';
        in
        {
          vm = pkgs.testers.runNixOSTest {
            name = "malaysia-drm";
            enableOCR = true;
            nodes.machine = machineConfig;
            nodes.hidpi = {
              imports = [ machineConfig ];
              hardware.display.edid.packages = [ hidpiEdid ];
              hardware.display.outputs."Virtual-1".edid = "hidpi.bin";
              boot.initrd.extraFirmwarePaths = [ "edid/hidpi.bin" ];
              virtualisation.qemu.options = [
                "-global virtio-gpu-device.xres=1600"
                "-global virtio-gpu-device.yres=900"
              ];
            };
            testScript =
              let
                typist = pkgs.writeShellScript "typist" ''
                  echo ready
                  touch /tmp/ready
                  read -r line
                  echo "$line" >/tmp/typed1
                  read -r line
                  echo "$line" >/tmp/typed2
                  sleep 600
                '';
                swipe = pkgs.writers.writePython3Bin "swipe" {
                  libraries = [ pkgs.python3Packages.libevdev ];
                } ''
                  import itertools
                  import os
                  import time
                  import libevdev
                  from libevdev import EV_ABS, EV_KEY, EV_SYN
                  from libevdev import InputAbsInfo, InputEvent

                  SPREAD = (-400, 0, 400)
                  STEPS = {
                      "up": (0, -40),
                      "down": (0, 40),
                      "left": (-40, 0),
                      "right": (40, 0),
                  }
                  KEYS = (
                      EV_KEY.BTN_LEFT,
                      EV_KEY.BTN_TOUCH,
                      EV_KEY.BTN_TOOL_FINGER,
                      EV_KEY.BTN_TOOL_DOUBLETAP,
                      EV_KEY.BTN_TOOL_TRIPLETAP,
                  )
                  POSITIONS = (
                      EV_ABS.ABS_X,
                      EV_ABS.ABS_Y,
                      EV_ABS.ABS_MT_POSITION_X,
                      EV_ABS.ABS_MT_POSITION_Y,
                  )

                  device = libevdev.Device()
                  device.name = "malaysia swipe touchpad"
                  device.enable(libevdev.INPUT_PROP_POINTER)
                  device.enable(libevdev.INPUT_PROP_BUTTONPAD)
                  for key in KEYS:
                      device.enable(key)
                  position = InputAbsInfo(minimum=0, maximum=4000, resolution=40)
                  for axis in POSITIONS:
                      device.enable(axis, position)
                  slots = InputAbsInfo(minimum=0, maximum=4)
                  device.enable(EV_ABS.ABS_MT_SLOT, slots)
                  ids = InputAbsInfo(minimum=0, maximum=65535)
                  device.enable(EV_ABS.ABS_MT_TRACKING_ID, ids)
                  uinput = device.create_uinput_device()
                  tracking_ids = itertools.count()


                  def send(events, touching):
                      uinput.send_events(events + [
                          InputEvent(EV_KEY.BTN_TOUCH, touching),
                          InputEvent(EV_KEY.BTN_TOOL_TRIPLETAP, touching),
                          InputEvent(EV_SYN.SYN_REPORT, 0),
                      ])


                  def swipe(direction):
                      dx, dy = STEPS[direction]
                      x, y = 2000 - 20 * dx, 2000 - 20 * dy
                      for step in range(41):
                          events = []
                          for slot, spread in enumerate(SPREAD):
                              events.append(InputEvent(EV_ABS.ABS_MT_SLOT, slot))
                              if step == 0:
                                  touch = next(tracking_ids)
                                  events.append(
                                      InputEvent(EV_ABS.ABS_MT_TRACKING_ID, touch))
                              events += [
                                  InputEvent(EV_ABS.ABS_MT_POSITION_X, x + spread),
                                  InputEvent(EV_ABS.ABS_MT_POSITION_Y, y),
                              ]
                          events += [
                              InputEvent(EV_ABS.ABS_X, x + SPREAD[0]),
                              InputEvent(EV_ABS.ABS_Y, y),
                          ]
                          send(events, 1)
                          x, y = x + dx, y + dy
                          time.sleep(0.01)
                      lift = []
                      for slot in range(len(SPREAD)):
                          lift += [
                              InputEvent(EV_ABS.ABS_MT_SLOT, slot),
                              InputEvent(EV_ABS.ABS_MT_TRACKING_ID, -1),
                          ]
                      send(lift, 0)


                  os.mkfifo("/tmp/swipe")
                  while True:
                      with open("/tmp/swipe") as fifo:
                          for line in fifo:
                              swipe(line.strip())
                '';
              in
              ''
                import subprocess
                import time
                from typing import Any

                def screen(name, node=machine):
                    node.screenshot(name)
                    ppm = subprocess.run(f"pngtopnm {node.out_dir}/{name}.png | ppmtoppm", shell=True, capture_output=True, check=True).stdout
                    _, size, _, data = ppm.split(b"\n", 3)
                    return int(size.split()[0]), data

                def bounds(points):
                    xs = [x for x, _ in points]
                    ys = [y for _, y in points]
                    return min(xs), min(ys), max(xs) - min(xs) + 1, max(ys) - min(ys) + 1

                def white_points(width, data):
                    return [(i // 3 % width, i // 3 // width) for i in range(0, len(data), 3) if data[i:i + 3] == b"\xff\xff\xff"]

                def white(name, node=machine):
                    return white_points(*screen(name, node))

                def point_at(x, y):
                    events: Any = [
                        {"type": "abs", "data": {"axis": "x", "value": round(x * 0x7fff / width)}},
                        {"type": "abs", "data": {"axis": "y", "value": round(y * 0x7fff / height)}}]
                    qmp = machine.qmp_client
                    assert qmp
                    qmp.send("input-send-event", {"events": events})
                    time.sleep(2)

                def click():
                    machine.send_monitor_command("mouse_button 1")
                    machine.send_monitor_command("mouse_button 0")

                try:
                    machine.wait_for_file("/run/user/1000/wayland-1", timeout=600)
                    machine.wait_until_succeeds("[ $(grep -c 'New device' /tmp/malaysia.log) -ge $(ls /dev/input/event* | wc -l) ]", timeout=120)
                    for _ in range(60):
                        machine.send_monitor_command("mouse_move 10 10")
                        fallback = white("cursor-fallback")
                        if fallback and bounds(fallback)[:2] != (0, 0):
                            break
                        time.sleep(1)
                    print("fallback", bounds(fallback), len(fallback))
                    assert bounds(fallback)[2:] == (16, 16) and len(fallback) == 256 and bounds(fallback)[:2] != (0, 0)
                    machine.succeed("su - alice -c 'XDG_RUNTIME_DIR=/run/user/1000 WAYLAND_DISPLAY=wayland-1 WAYLAND_DEBUG=1 foot -o font=monospace:size=24 ${typist}' >/tmp/foot.log 2>&1 &")
                    machine.wait_for_file("/tmp/ready", timeout=300)
                    machine.wait_for_text("ready", timeout=300)
                    machine.send_chars("malaysia\n")
                    machine.wait_until_succeeds("[ \"$(cat /tmp/typed1)\" = malaysia ]", timeout=120)
                    machine.screenshot("typed")
                    machine.send_key("ctrl-alt-f2")
                    machine.wait_until_succeeds("[ $(fgconsole) = 2 ]", timeout=60)
                    machine.wait_until_succeeds("grep -q PauseSession /tmp/malaysia.log", timeout=60)
                    machine.succeed("chvt 1")
                    machine.wait_until_succeeds("grep -q ActivateSession /tmp/malaysia.log", timeout=60)
                    machine.wait_until_succeeds("[ $(sed -n '/ActivateSession/,$p' /tmp/malaysia.log | grep -c 'New device') -ge $(grep -c 'Removed device' /tmp/malaysia.log) ]", timeout=60)
                    machine.send_chars("again\n")
                    machine.wait_until_succeeds("[ \"$(cat /tmp/typed2)\" = again ]", timeout=120)
                    machine.screenshot("resumed")
                    machine.send_monitor_command("mouse_move -5000 -5000")
                    machine.send_monitor_command("mouse_move 200 200")
                    machine.wait_until_succeeds("grep -q 'wl_pointer#[0-9]*\\.enter' /tmp/foot.log", timeout=60)
                    machine.wait_until_succeeds("grep -qE 'wl_pointer#[0-9]*\\.set_cursor|wp_cursor_shape_device_v1#[0-9]*\\.set_shape' /tmp/foot.log", timeout=60)
                    machine.send_monitor_command("mouse_move 5000 5000")
                    machine.wait_until_succeeds("grep -q 'wl_pointer#[0-9]*\\.leave' /tmp/foot.log", timeout=60)
                    for _ in range(60):
                        _, away = screen("cursor-away")
                        if away[-3:] == b"\xff\xff\xff":
                            break
                        time.sleep(1)
                    machine.succeed("su - alice -c 'XDG_RUNTIME_DIR=/run/user/1000 WAYLAND_DISPLAY=wayland-1 GDK_BACKEND=wayland mousepad >/tmp/mousepad.log 2>&1 &'")
                    machine.wait_for_text("Mousepad", timeout=300)
                    machine.send_key("alt-f")
                    machine.wait_for_text("Save ?As", timeout=300)
                    machine.screenshot("menu")
                    machine.send_key("esc")
                    time.sleep(1)
                    machine.send_chars("zebra")
                    machine.wait_for_text("zebra", timeout=300)
                    machine.screenshot("menu-closed")
                    machine.send_key("f11")
                    time.sleep(3)
                    _, data = screen("full-screen")
                    assert data[:3] != bytes([25, 25, 31]), "the editor does not fill the display"
                    machine.send_key("ctrl-alt-f")
                    time.sleep(3)
                    _, data = screen("left-full-screen")
                    assert data[:3] == bytes([25, 25, 31]), "the editor did not leave full screen"
                    machine.succeed("${pkgs.desktop-file-utils}/bin/desktop-file-validate /run/current-system/sw/share/applications/org.malaysia.Expansion.desktop")
                    machine.succeed("test -f /run/current-system/sw/share/icons/hicolor/scalable/apps/org.malaysia.Expansion.svg")
                    toggle = "su - alice -c 'XDG_RUNTIME_DIR=/run/user/1000 WAYLAND_DISPLAY=wayland-1 malaysia-expansion'"
                    machine.succeed(toggle)
                    time.sleep(2)
                    _, data = screen("expansion-by-request")
                    assert data[:3] == bytes([33, 33, 39]), "malaysia-expansion did not open Expansion"
                    machine.succeed(toggle)
                    time.sleep(2)
                    _, data = screen("expansion-closed-by-request")
                    assert data[:3] == bytes([25, 25, 31]), "malaysia-expansion did not close Expansion"
                    machine.send_key("ctrl-alt-right")
                    time.sleep(3)
                    width, data = screen("split-view")
                    height = len(data) // 3 // width
                    middle = 3 * (height // 4 * width + width // 2)
                    assert data[middle:middle + 3] == bytes([0, 0, 0]), "no black divider in the middle of a Split View"
                    point_at(width // 2, height // 4)
                    machine.send_monitor_command("mouse_button 1")
                    point_at(width // 2 + 200, height // 4)
                    machine.send_monitor_command("mouse_button 0")
                    time.sleep(2)
                    _, data = screen("split-view-dragged")
                    moved = 3 * ((height // 4 + 100) * width + width // 2 + 200)
                    assert data[moved:moved + 3] == bytes([0, 0, 0]), "the divider did not follow the drag"
                    point_at(width // 4, height // 2)
                    click()
                    time.sleep(1)
                    machine.send_key("ctrl-alt-f")
                    time.sleep(3)
                    machine.send_key("ctrl-right")
                    time.sleep(2)
                    machine.send_key("ctrl-alt-f")
                    time.sleep(3)
                    _, data = screen("split-view-left")
                    assert data[:3] == bytes([25, 25, 31]), "Split View did not end"
                    devices = int(machine.succeed("grep -c 'New device' /tmp/malaysia.log"))
                    machine.succeed("${swipe}/bin/swipe >/tmp/swipe.log 2>&1 &")
                    machine.wait_for_file("/tmp/swipe", timeout=60)
                    machine.wait_until_succeeds(f"[ $(grep -c 'New device' /tmp/malaysia.log) -gt {devices} ]", timeout=60)
                    machine.succeed("echo up >/tmp/swipe")
                    covered = []
                    while covered.count(True) < 12 and len(covered) < 200:
                        covered.append(screen("swipe-opening")[1][:3] != bytes([25, 25, 31]))
                    assert True in covered and False not in covered[covered.index(True):], f"the strip left the top edge while Expansion opened: {covered}"
                    time.sleep(2)
                    _, data = screen("swipe-up")
                    assert data[:3] == bytes([33, 33, 39]), "three fingers up did not open Expansion"
                    machine.succeed("echo down >/tmp/swipe")
                    time.sleep(3)
                    _, data = screen("swipe-down")
                    assert data[:3] == bytes([25, 25, 31]), "three fingers down did not close Expansion"
                    machine.send_key("ctrl-up")
                    time.sleep(2)
                    width, data = screen("strip")
                    height = len(data) // 3 // width
                    assert data[:3] == bytes([33, 33, 39]), f"the strip is not the blurred Desktop under its veil: {list(data[:3])}"
                    point_at(width // 2, 20)
                    point_at(width - 27, 77)
                    click()
                    time.sleep(2)
                    _, data = screen("strip-added")
                    left = round(width / 2 + 16)
                    under_second_thumbnail = [3 * (y * width + x) for y in range(120, 146) for x in range(left, left + 90 * width // height)]
                    assert any(min(data[i:i + 3]) >= 200 for i in under_second_thumbnail), "no name under the second thumbnail"
                    machine.send_key("ctrl-2")
                    time.sleep(3)
                    _, data = screen("no-windows")
                    capsule = [3 * (y * width + x) for y in range(height * 7 // 20, height * 3 // 4) for x in range(width // 2 - 150, width // 2 + 150)]
                    assert sum(abs(data[i] - 105) <= 3 and abs(data[i + 2] - 108) <= 3 for i in capsule) > 500, "no capsule on the empty Desktop"
                    machine.send_key("ctrl-1")
                    machine.wait_for_text("zebra", timeout=300)
                    point_at(round(width / 2 + 16 + 45 * width / height), 74)
                    click()
                    for _ in range(60):
                        if "zebra" not in machine.get_screen_text():
                            break
                        time.sleep(1)
                    else:
                        raise AssertionError("the first Desktop is still shown")
                    time.sleep(2)
                    _, second = screen("second-desktop")
                    machine.succeed("echo right >/tmp/swipe")
                    machine.wait_for_text("zebra", timeout=300)
                    machine.succeed("echo left >/tmp/swipe")
                    time.sleep(3)
                    _, data = screen("swipe-left")
                    assert data == second, "three fingers left did not slide back to the second Desktop"
                    machine.send_key("ctrl-left")
                    machine.wait_for_text("zebra", timeout=300)
                    machine.send_key("ctrl-alt-backspace")
                    machine.wait_until_fails("pgrep -x malaysia-compos", timeout=60)
                    machine.wait_for_file("/tmp/exit", timeout=60)
                    machine.send_chars("tty >/tmp/tty\n")
                    machine.wait_until_succeeds("grep -qx /dev/tty1 /tmp/tty", timeout=60)
                    machine.screenshot("text-vt")
                finally:
                    print(machine.execute("cat /tmp/swipe.log /tmp/malaysia.log /tmp/typed1 /tmp/typed2; grep -c wl_pointer /tmp/foot.log; grep -m5 'wl_pointer#[0-9]*\\.\\(enter\\|motion\\)' /tmp/foot.log")[1])
                compositor_log = machine.succeed("cat /tmp/malaysia.log")
                assert machine.succeed("cat /tmp/exit").strip() == "0"
                assert machine.succeed("fgconsole").strip() == "1"
                assert "drm backend path=/dev/dri/card0" in compositor_log
                assert "scale=1.0" in compositor_log
                for line in compositor_log.splitlines():
                    assert "ERROR" not in line, line
                machine.shutdown()

                try:
                    hidpi.wait_for_file("/run/user/1000/wayland-1", timeout=600)
                    hidpi.succeed("grep -q 'native mode.*width=1600 height=900.*scale=1.6666666666666667' /tmp/malaysia.log")
                    hidpi.wait_until_succeeds("[ $(grep -c 'New device' /tmp/malaysia.log) -ge $(ls /dev/input/event* | wc -l) ]", timeout=120)
                    for _ in range(60):
                        hidpi.send_monitor_command("mouse_move 10 10")
                        fallback = white("hidpi-cursor-fallback", hidpi)
                        if fallback and bounds(fallback)[:2] != (0, 0):
                            break
                        time.sleep(1)
                    print("hidpi fallback", bounds(fallback), len(fallback))
                    assert bounds(fallback)[2:] == (27, 27) and len(fallback) == 729
                    hidpi.send_monitor_command("mouse_move 5000 5000")
                    for _ in range(60):
                        corner = white("hidpi-corner", hidpi)
                        if corner and bounds(corner)[:2] == (1598, 898):
                            break
                        time.sleep(1)
                    print("hidpi corner", bounds(corner), len(corner))
                    assert bounds(corner) == (1598, 898, 2, 2) and len(corner) == 4
                    hidpi.succeed("su - alice -c 'XDG_RUNTIME_DIR=/run/user/1000 WAYLAND_DISPLAY=wayland-1 WAYLAND_DEBUG=1 foot -o font=monospace:size=24 ${typist}' >/tmp/foot.log 2>&1 &")
                    hidpi.wait_for_file("/tmp/ready", timeout=300)
                    hidpi.send_chars("malaysia\n")
                    hidpi.wait_until_succeeds("[ \"$(cat /tmp/typed1)\" = malaysia ]", timeout=120)
                    hidpi.wait_for_text("malaysia", timeout=300)
                    hidpi.screenshot("hidpi-typed")
                    hidpi.succeed("grep -q 'wl_output#[0-9]*\\.scale(2)' /tmp/foot.log")
                    hidpi.succeed("grep -q 'preferred_scale(200)' /tmp/foot.log")
                    hidpi.succeed("grep -q 'set_destination(' /tmp/foot.log")
                finally:
                    print(hidpi.execute("grep -v 'GL Extensions\\|EGL.*extensions' /tmp/malaysia.log")[1])
              '';
          };
          session = pkgs.testers.runNixOSTest {
            name = "malaysia-session";
            nodes.machine = {
              imports = [ self.nixosModules.default ];
              programs.malaysia.enable = true;
              users.users.alice = {
                isNormalUser = true;
                uid = 1000;
                linger = true;
                password = "alice-lock-test";
              };
              environment.systemPackages = [
                pkgs.xdpyinfo
                pkgs.wayland-utils
              ];
              services.displayManager = {
                gdm.enable = true;
                autoLogin = {
                  enable = true;
                  user = "alice";
                };
                defaultSession = "malaysia";
              };
              virtualisation.qemu.options = [
                "-vga none"
                "-device virtio-gpu-pci"
              ];
              virtualisation.memorySize = 2048;
            };
            testScript = ''
              import json
              from typing import Any

              user = "su - alice -c 'XDG_RUNTIME_DIR=/run/user/1000 systemctl --user %s'"
              try:
                  machine.wait_until_succeeds("test -s /run/user/1000/malaysia/session-display", timeout=600)
                  machine.wait_until_succeeds(user % "is-active graphical-session.target", timeout=120)
                  machine.succeed(user % "show-environment | grep -q '^WAYLAND_DISPLAY=wayland-'")
                  machine.wait_until_succeeds(user % "is-active fushi.service", timeout=120)
                  machine.wait_until_succeeds("test ! -s /run/user/1000/malaysia/session.log", timeout=60)
                  machine.succeed("su - alice -c 'XDG_RUNTIME_DIR=/run/user/1000 malaysia-prefsd write logs keep true'")
                  machine.succeed("test -f /run/current-system/sw/share/icons/Malaysia/index.theme")
                  machine.succeed("test -f /run/current-system/sw/share/wallpapers/Collapse.heic")
                  machine.succeed("cd /run/current-system/sw/share/malaysia && test -d characters -a -d surround -a -d tool-providers")
                  machine.wait_until_succeeds("su - alice -c 'test -w /run/usbmuxd'", timeout=60)
                  machine.succeed("busctl get-property org.freedesktop.UPower /org/freedesktop/UPower org.freedesktop.UPower OnBattery")
                  machine.sleep(10)
                  for component in ("menubar", "greetings"):
                      machine.succeed(f"pgrep -u alice -f 'malaysia-shell {component}'")
                  for component in ("dock", "haibara", "media-keys", "notifications", "screenshot", "switcher", "widgets"):
                      machine.fail(f"pgrep -u alice -f 'malaysia-shell {component}'")
                  machine.succeed("su - alice -c 'mkdir -p ~/Downloads ~/.config/autostart && echo thumbnail >~/Downloads/note.txt'")
                  machine.succeed("su - alice -c 'printf \"[Desktop Entry]\\nType=Application\\nName=Item\\nExec=sleep infinity\\n\" >~/.config/autostart/item.desktop'")
                  machine.succeed("su - alice -c 'mkdir -p ~/.local/state/malaysia && touch ~/.local/state/malaysia/greetings-done'")
                  machine.succeed("pkill -u alice -f 'malaysia-shell greetings'")
                  for component in ("dock", "media-keys", "notifications", "screenshot", "switcher", "widgets"):
                      machine.wait_until_succeeds(f"pgrep -u alice -f 'malaysia-shell {component}'", timeout=60)
                  machine.wait_until_succeeds("grep -q /app-malaysia-item- /proc/$(pgrep -u alice -x sleep)/cgroup", timeout=60)
                  machine.wait_until_succeeds("ls /home/alice/.cache/thumbnails/*/*.png", timeout=180)
                  machine.succeed("grep -qz '^XDG_CURRENT_DESKTOP=malaysia:X-Malaysia$' /proc/$(pgrep -u alice -f 'malaysia-shell menubar')/environ")
                  machine.succeed("grep -qz '^NIXOS_OZONE_WL=1$' /proc/$(pgrep -u alice -f 'malaysia-shell menubar')/environ")
                  x11_display = machine.succeed(user % "show-environment | sed -n 's/^DISPLAY=//p'").strip()
                  machine.succeed(f"grep -qz '^DISPLAY={x11_display}$' /proc/$(pgrep -u alice -f 'malaysia-shell menubar')/environ")
                  machine.succeed(f"su - alice -c 'DISPLAY={x11_display} xdpyinfo' | grep -q 'X.Org Foundation'")
                  globals = machine.succeed("su - alice -c 'XDG_RUNTIME_DIR=/run/user/1000 WAYLAND_DISPLAY=wayland-1 wayland-info'")
                  for interface in ("zwp_primary_selection_device_manager_v1", "zwp_pointer_constraints_v1", "zwp_relative_pointer_manager_v1", "zwp_text_input_manager_v3", "zwp_input_method_manager_v2", "zwp_virtual_keyboard_manager_v1", "wp_security_context_manager_v1"):
                      assert f"'{interface}'" in globals, interface
                  print("drm syncobj served:", "'wp_linux_drm_syncobj_manager_v1'" in globals)
                  machine.succeed("su - alice -c 'mkdir -p ~/.config/malaysia && printf \"agent-control = true\\n[agent-apps.\\\"org.malaysia.Expansion\\\"]\\nallowed = true\\n\" >~/.config/malaysia/privacy.domain'")
                  alice = "su - alice -c 'export XDG_RUNTIME_DIR=/run/user/1000 DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/1000/bus WAYLAND_DISPLAY=wayland-1; %s'"
                  def windows(tool="list_windows", arguments="{}"):
                      reply = machine.succeed(alice % f'busctl --user --timeout=120 --json=short call org.malaysia.Compositor.Tools /org/malaysia/Tools1 org.malaysia.Tools1 CallTool ss {tool} "{arguments}"')
                      return json.loads(json.loads(reply)["data"][0])["structuredContent"]
                  machine.succeed(alice % "systemd-run --user --scope --unit=app-nap-test foot >/tmp/nap-test.log 2>&1 &")
                  for _ in range(60):
                      feet = [window for window in windows()["windows"] if window["app_id"] == "foot"]
                      if feet:
                          break
                      machine.sleep(1)
                  foot = feet[0]
                  scope = "/sys/fs/cgroup" + machine.succeed(user % "show -p ControlGroup --value app-nap-test.scope").strip()
                  machine.sleep(3)
                  machine.screenshot("nap-shown")
                  before = int(machine.succeed(f"cat {scope}/memory.current"))
                  display = windows("list_displays")["displays"][0]
                  place = {"x": (foot["x"] + 17) / display["width"], "y": (foot["y"] + 16) / display["height"]}
                  events: Any = [{"type": "abs", "data": {"axis": axis, "value": round(at * 0x7fff)}} for axis, at in place.items()]
                  qmp = machine.qmp_client
                  assert qmp
                  qmp.send("input-send-event", {"events": events})
                  for _ in range(10):
                      machine.sleep(3)
                      if all(window["hidden"] for window in windows()["windows"] if window["app_id"] == "foot"):
                          break
                      machine.send_monitor_command("mouse_button 1")
                      machine.send_monitor_command("mouse_button 0")
                  machine.wait_until_succeeds(f"grep -qx 1 {scope}/cpu.idle", timeout=30)
                  assert [window["hidden"] for window in windows()["windows"] if window["app_id"] == "foot"] == [True]
                  machine.screenshot("nap-hidden")
                  machine.wait_until_succeeds("grep -q 'gave its idle memory back' /run/user/1000/malaysia/session.log", timeout=90)
                  print("nap memory", before, int(machine.succeed(f"cat {scope}/memory.current")))
                  windows("focus_window", '{\\"window\\":%d}' % foot["window"])
                  machine.wait_until_fails(f"grep -qx 1 {scope}/cpu.idle", timeout=30)
                  assert [window["hidden"] for window in windows()["windows"] if window["app_id"] == "foot"] == [False]
                  machine.sleep(2)
                  machine.screenshot("nap-back")
                  machine.succeed(user % "stop app-nap-test.scope")
                  machine.screenshot("session")
                  machine.fail("su - alice -c 'XDG_RUNTIME_DIR=/run/user/1000 malaysia-session'")
                  session = machine.succeed("loginctl list-sessions --no-legend | awk '$3 == \"alice\" && $4 == \"seat0\" {print $1; exit}'").strip()
                  locked_hint = f"loginctl show-session -p LockedHint --value {session} | grep -qx "
                  machine.succeed("systemd-inhibit --list --no-legend | grep -q 'Malaysia.*sleep.*delay'")
                  machine.succeed(f"loginctl lock-session {session}")
                  machine.wait_until_succeeds("grep -q 'session locked' /run/user/1000/malaysia/session.log", timeout=120)
                  machine.wait_until_succeeds(locked_hint + "yes", timeout=60)
                  machine.sleep(5)
                  machine.screenshot("locked")
                  machine.send_chars("not-the-password\n", delay=0.3)
                  machine.sleep(10)
                  machine.fail("grep -q 'session unlocked' /run/user/1000/malaysia/session.log")
                  machine.send_chars("alice-lock-test\n", delay=0.3)
                  machine.wait_until_succeeds("grep -q 'session unlocked' /run/user/1000/malaysia/session.log", timeout=60)
                  machine.wait_until_succeeds(locked_hint + "no", timeout=60)
                  machine.succeed(f"loginctl lock-session {session}")
                  machine.wait_until_succeeds("[ $(grep -c 'session locked' /run/user/1000/malaysia/session.log) -ge 2 ]", timeout=120)
                  machine.succeed(f"loginctl unlock-session {session}")
                  machine.wait_until_succeeds("[ $(grep -c 'session unlocked' /run/user/1000/malaysia/session.log) -ge 2 ]", timeout=60)
                  machine.wait_until_succeeds(locked_hint + "no", timeout=60)
                  machine.succeed("su - alice -c 'printf \"display-sleep-seconds = 6\\nidle-timeout-seconds = 3\\n\" >~/.config/malaysia/lock-screen.domain'")
                  machine.wait_until_succeeds("grep -q 'display asleep' /run/user/1000/malaysia/session.log", timeout=60)
                  machine.wait_until_succeeds("[ $(grep -c 'session locked' /run/user/1000/malaysia/session.log) -ge 3 ]", timeout=120)
                  machine.wait_until_succeeds(locked_hint + "yes", timeout=60)
                  print(machine.succeed("cat /sys/class/drm/card*-Virtual-1/dpms"))
                  machine.send_key("shift")
                  machine.wait_until_succeeds("grep -q 'display awake' /run/user/1000/malaysia/session.log", timeout=60)
                  machine.succeed("su - alice -c 'rm ~/.config/malaysia/lock-screen.domain'")
                  machine.sleep(5)
                  machine.screenshot("awake-locked")
                  machine.send_chars("alice-lock-test\n", delay=0.3)
                  machine.wait_until_succeeds("[ $(grep -c 'session unlocked' /run/user/1000/malaysia/session.log) -ge 3 ]", timeout=60)
                  machine.succeed(user % "kill --signal=SIGABRT --kill-whom=main malaysia-shell@dock.service")
                  machine.wait_until_succeeds(user % "show -p NRestarts --value malaysia-shell@dock.service | grep -qx 1", timeout=60)
                  machine.wait_until_succeeds(user % "is-active malaysia-shell@dock.service", timeout=60)
                  machine.succeed(f"loginctl terminate-session {session}")
                  machine.wait_until_fails("pgrep -u alice -x malaysia-compos", timeout=120)
                  machine.wait_until_fails(user % "is-active malaysia-session.target", timeout=120)
                  machine.wait_until_fails(user % "show-environment | grep -q '^WAYLAND_DISPLAY='", timeout=60)
              finally:
                  print(machine.execute("cat /run/user/1000/malaysia/session.log")[1])
            '';
          };
          first-account =
            let
              password = "first-account-test";
              malaysia = {
                imports = [ self.nixosModules.default ];
                programs.malaysia.enable = true;
              };
              fixed = nixpkgs.lib.nixosSystem {
                modules = [
                  malaysia
                  {
                    nixpkgs.hostPlatform = system;
                    users.mutableUsers = false;
                  }
                ];
              };
              standIn = pkgs.writers.writePython3 "first-account-stand-in" { flakeIgnore = [ "E501" ]; } ''
                import json
                import os
                import pathlib
                import socket
                import struct
                import subprocess

                ACCOUNTS = "org.freedesktop.Accounts"
                setup = pathlib.Path.home()
                account = setup / "account"


                def call(*arguments):
                    return subprocess.run(["busctl", "--allow-interactive-authorization=no", "call", *arguments], check=True, capture_output=True, text=True).stdout


                def ask(**request):
                    body = json.dumps(request).encode()
                    greetd.sendall(struct.pack("=I", len(body)) + body)
                    size, = struct.unpack("=I", greetd.recv(4, socket.MSG_WAITALL))
                    return json.loads(greetd.recv(size, socket.MSG_WAITALL))


                try:
                    call("org.freedesktop.hostname1", "/org/freedesktop/hostname1", "org.freedesktop.hostname1", "SetStaticHostname", "sb", "taken", "false")
                    raise SystemExit("the rule allows more than its list")
                except subprocess.CalledProcessError:
                    pass
                if not account.exists():
                    for choice in ("new", "kept"):
                        (setup / f".config/malaysia/{choice}.domain").write_text("from = \"setup\"\n")
                    account.write_text("ana")
                    call(ACCOUNTS, "/org/freedesktop/Accounts", ACCOUNTS, "CreateUser", "ssi", "ana", "Ana", "1")
                else:
                    user = call(ACCOUNTS, "/org/freedesktop/Accounts", ACCOUNTS, "FindUserByName", "s", account.read_text()).split('"')[1]
                    digest = subprocess.run(["${pkgs.mkpasswd}/bin/mkpasswd", "${password}"], check=True, capture_output=True, text=True).stdout.strip()
                    call(ACCOUNTS, user, f"{ACCOUNTS}.User", "SetPassword", "ss", digest, "")
                    greetd = socket.socket(socket.AF_UNIX)
                    greetd.connect(os.environ["GREETD_SOCK"])
                    answer = ask(type="create_session", username="ana")
                    while answer["type"] == "auth_message":
                        secret = answer["auth_message_type"] == "secret"
                        answer = ask(type="post_auth_message_response", response="${password}" if secret else None)
                    assert answer["type"] == "success", answer
                    answer = ask(type="start_session", cmd=["malaysia-session"], env=[])
                    assert answer["type"] == "success", answer
                call("org.freedesktop.login1", "/org/freedesktop/login1", "org.freedesktop.login1.Manager", "TerminateSession", "s", "auto")
              '';
              computer = {
                virtualisation.qemu.options = [
                  "-vga none"
                  "-device virtio-gpu-pci"
                ];
                virtualisation.memorySize = 2048;
              };
            in
            assert nixpkgs.lib.any (nixpkgs.lib.hasInfix "no normal account is declared") fixed.config.warnings;
            assert fixed.config.systemd.services.malaysia-first-account.wantedBy == [ ];
            pkgs.testers.runNixOSTest {
              name = "malaysia-first-account";
              nodes.empty = {
                imports = [
                  malaysia
                  computer
                ];
                services.displayManager.gdm.enable = true;
                systemd.user.services.first-account-stand-in = {
                  wantedBy = [ "graphical-session.target" ];
                  unitConfig.ConditionUser = "malaysia-setup";
                  serviceConfig.ExecStart = standIn;
                };
              };
              nodes.declared = {
                imports = [
                  malaysia
                  computer
                ];
                users.users.alice.isNormalUser = true;
              };
              nodes.switched = {
                imports = [ computer ];
                system.switch.enable = true;
                specialisation.malaysia.configuration = malaysia;
              };
              testScript = ''
                service = "malaysia-first-account.service"
                session = "/run/user/$(id -u %s)/malaysia/session"


                def state(machine):
                    return machine.succeed(f"systemctl show -p ActiveState --value {service}").strip()


                try:
                    empty.wait_until_succeeds("test -s /var/lib/malaysia-setup/account", timeout=900)
                    empty.wait_for_unit("multi-user.target", timeout=300)
                    empty.wait_for_unit("display-manager.service", timeout=600)
                    empty.succeed("passwd -S ana | grep -q '^ana L '")
                    empty.fail("test -e /var/lib/malaysia-setup/done")
                    empty.succeed("install -d -o ana /home/ana/.config/malaysia /home/ana/.local/state/malaysia")
                    empty.succeed("echo 'from = \"ana\"' >/home/ana/.config/malaysia/kept.domain; touch /home/ana/.local/state/malaysia/greetings-done; chown -R ana /home/ana/.config /home/ana/.local")
                    empty.shutdown()

                    empty.wait_until_succeeds(f"test -s {session % 'ana'}-display", timeout=900)
                    assert state(empty) == "activating"
                    empty.wait_for_unit("multi-user.target", timeout=300)
                    empty.fail("systemctl is-active display-manager.service")
                    empty.succeed("grep -q setup /home/ana/.config/malaysia/new.domain")
                    empty.succeed("grep -q ana /home/ana/.config/malaysia/kept.domain")
                    empty.succeed("test -e /home/ana/.local/state/malaysia/first-account")
                    empty.fail("test -e /home/ana/.local/state/malaysia/greetings-done")
                    empty.wait_until_succeeds("su - ana -c 'XDG_RUNTIME_DIR=/run/user/$(id -u) busctl --user get-property org.freedesktop.secrets /org/freedesktop/secrets/collection/login org.freedesktop.Secret.Collection Locked' | grep -qx 'b false'", timeout=120)
                    empty.wait_until_fails("pgrep -u malaysia-setup", timeout=120)
                    empty.fail("runuser -u malaysia-setup -- busctl --allow-interactive-authorization=no call org.freedesktop.Accounts /org/freedesktop/Accounts org.freedesktop.Accounts CreateUser ssi eve Eve 1")
                    empty.sleep(20)
                    empty.screenshot("first-session")
                    empty.succeed("loginctl terminate-session $(loginctl list-sessions --no-legend | awk '$3 == \"ana\" && $4 == \"seat0\" {print $1; exit}')")
                    empty.wait_for_unit("display-manager.service", timeout=300)
                    empty.succeed("test -e /var/lib/malaysia-setup/done")
                    assert state(empty) == "inactive"
                    empty.sleep(30)
                    empty.screenshot("login-screen")
                    empty.shutdown()

                    empty.wait_for_unit("display-manager.service", timeout=900)
                    empty.succeed(f"systemctl show -p ConditionResult --value {service} | grep -qx no")
                    empty.fail("pgrep -u malaysia-setup")
                finally:
                    print(empty.execute(f"journalctl -b -u {service}; cat {session % 'malaysia-setup'}.log {session % 'ana'}.log")[1])
                empty.shutdown()

                declared.wait_for_unit("multi-user.target", timeout=900)
                declared.wait_until_succeeds("test -e /var/lib/malaysia-setup/done", timeout=120)
                assert state(declared) == "inactive"
                declared.wait_for_unit("getty@tty1.service")
                assert declared.succeed("fgconsole").strip() == "1"
                declared.shutdown()

                switched.wait_for_unit("multi-user.target", timeout=900)
                switched.succeed("/run/current-system/specialisation/malaysia/bin/switch-to-configuration test")
                assert state(switched) == "inactive"
                switched.succeed(f"systemctl start --no-block {service}")
                switched.wait_until_succeeds(f"test -s {session % 'malaysia-setup'}-display", timeout=300)
              '';
            };
        }
      );

      devShells = forAllSystems (
        system:
        let
          pkgs = nixpkgs.legacyPackages.${system};
        in
        {
          default = pkgs.mkShell {
            inputsFrom = [
              self.packages.${system}.default
              self.packages.${system}.dictation
            ];
            packages = with pkgs; [
              clippy
              dbus
              foot
              mold
              pipewire
              rustfmt
              wireplumber
              (xwaylandSatellite pkgs)
            ];
            inherit (self.packages.${system}.default) SKIA_BINARIES_URL;
            RUSTFLAGS = "-C link-arg=-fuse-ld=mold";
            LD_LIBRARY_PATH = pkgs.lib.makeLibraryPath (
              with pkgs;
              [
                libglvnd
                mesa
                vulkan-loader
                wayland
              ]
            );
            VK_DRIVER_FILES = "${pkgs.mesa}/share/vulkan/icd.d";
            LIBVA_DRIVERS_PATH = "${pkgs.mesa}/lib/dri";
            __EGL_VENDOR_LIBRARY_DIRS = "${pkgs.mesa}/share/glvnd/egl_vendor.d";
            GBM_BACKENDS_PATH = "${pkgs.mesa}/lib/gbm";
            hardeningDisable = [ "fortify" ];
          };
        }
      );
    };
}
