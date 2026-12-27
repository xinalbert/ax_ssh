Name:           axssh
Version:        %{axssh_version}
Release:        %{axssh_release}
Summary:        Terminal workspace for SSH, Telnet, and serial sessions
License:        GPL-3.0-only
Requires:       hicolor-icon-theme
# winit loads this library dynamically; RPM cannot infer the dependency.
Requires:       libxkbcommon-x11.so.0()(64bit)

%description
AxSSH is a desktop terminal workspace with SSH, SFTP, Telnet, serial,
and local shell support.

%install
cd "%{_sourcedir}"
install -Dm755 "%{axssh_binary}" "%{buildroot}%{_bindir}/ax_ssh"
install -Dm644 packaging/linux/axssh.desktop "%{buildroot}%{_datadir}/applications/axssh.desktop"
for size in 16 24 32 48 64 128 256 512 1024; do
    install -Dm644 "assets/ion/terminal_icon_all_formats/terminal_icon_${size}.png" \
        "%{buildroot}%{_datadir}/icons/hicolor/${size}x${size}/apps/axssh.png"
done
install -d "%{buildroot}%{_datadir}/ax_ssh/assets/fonts"
install -m644 assets/fonts/* "%{buildroot}%{_datadir}/ax_ssh/assets/fonts/"
install -d "%{buildroot}%{_datadir}/licenses/%{name}"
install -m644 LICENSE THIRD_PARTY_NOTICES.md "%{buildroot}%{_datadir}/licenses/%{name}/"

%files
%{_bindir}/ax_ssh
%{_datadir}/applications/axssh.desktop
%{_datadir}/icons/hicolor/*/apps/axssh.png
%{_datadir}/ax_ssh/
%dir %{_datadir}/licenses/%{name}
%license %{_datadir}/licenses/%{name}/LICENSE
%license %{_datadir}/licenses/%{name}/THIRD_PARTY_NOTICES.md
