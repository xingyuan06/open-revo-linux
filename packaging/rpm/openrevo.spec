# 从现成的便携版构建：scripts/make-rpm.sh 通过 --define 传入路径
# （bundle、pkgsrc、drvsrc、icon、licfile）和版本（or_version、drv_version）。

# Qt 和 ICU 位于 /opt/openrevo 内：不要将它们声明为 Provides，也不要
# 依赖系统的 libQt6*。其余依赖（libGL、xcb、wayland……）
# rpmbuild 会自动识别。
%global __provides_exclude_from ^/opt/openrevo/.*$
%global __requires_exclude ^lib(Qt6|icu).*$
%global debug_package %{nil}
%global _build_id_links none

Name:           openrevo
Version:        %{or_version}
Release:        1
Summary:        MECHREVO（Uniwill）笔记本的性能模式与充电配置
License:        GPL-3.0-or-later AND GPL-2.0-only
URL:            https://github.com/AbyssMoon/open-revo-linux
ExclusiveArch:  x86_64

Requires:       dkms
Requires:       kernel-devel
Conflicts:      tuxedo-drivers
%{?systemd_requires}

%description
MECHREVO 笔记本（基于 Uniwill / TongFang 平台）的性能模式（办公 / 均衡 / 极速）、
电池充电配置和 Fn Lock。
包含 openrevod 守护进程（systemd）、登录时启动的托盘界面、
openrevo 命令行和带 MECHREVO 补丁的 tuxedo-drivers（由 DKMS 构建）。

%prep
%build

%install
install -d %{buildroot}/opt/openrevo
cp -a %{bundle}/{bin,lib,plugins,qml} %{buildroot}/opt/openrevo/
install -Dm755 %{pkgsrc}/dkms-setup.sh %{buildroot}/opt/openrevo/libexec/dkms-setup.sh

install -Dm755 %{pkgsrc}/openrevo-gui %{buildroot}%{_bindir}/openrevo-gui
ln -s ../../opt/openrevo/bin/openrevo %{buildroot}%{_bindir}/openrevo

install -Dm644 %{pkgsrc}/openrevod.service %{buildroot}%{_unitdir}/openrevod.service
install -Dm644 %{pkgsrc}/modules-load.conf %{buildroot}%{_modulesloaddir}/openrevo.conf
install -Dm644 %{drvsrc}/blacklist.conf %{buildroot}%{_modprobedir}/openrevo.conf

install -Dm644 %{pkgsrc}/openrevo.desktop %{buildroot}%{_datadir}/applications/openrevo.desktop
install -Dm644 %{pkgsrc}/openrevo-autostart.desktop %{buildroot}%{_sysconfdir}/xdg/autostart/openrevo.desktop
install -Dm644 %{icon} %{buildroot}%{_datadir}/icons/hicolor/scalable/apps/openrevo.svg

S=%{buildroot}%{_usrsrc}/openrevo-drivers-%{drv_version}
install -d "$S"
cp -a %{drvsrc}/src/. "$S/"
cp %{pkgsrc}/build-module.sh "$S/"
sed 's/@VERSION@/%{drv_version}/' %{pkgsrc}/dkms.conf > "$S/dkms.conf"

install -d %{buildroot}%{_sharedstatedir}/openrevo
install -Dm644 %{licfile} %{buildroot}%{_defaultlicensedir}/openrevo/LICENSE
install -Dm644 %{drvsrc}/LICENSE %{buildroot}%{_defaultlicensedir}/openrevo/LICENSE.tuxedo-drivers

%post
/opt/openrevo/libexec/dkms-setup.sh install %{drv_version} || exit 1
%systemd_post openrevod.service
if [ $1 -eq 1 ]; then
    systemctl enable --now openrevod.service || :
fi

%preun
%systemd_preun openrevod.service
if [ $1 -eq 0 ]; then
    /opt/openrevo/libexec/dkms-setup.sh remove %{drv_version}
fi

%postun
%systemd_postun_with_restart openrevod.service

%files
%license %{_defaultlicensedir}/openrevo/LICENSE
%license %{_defaultlicensedir}/openrevo/LICENSE.tuxedo-drivers
/opt/openrevo
%{_bindir}/openrevo
%{_bindir}/openrevo-gui
%{_unitdir}/openrevod.service
%{_modulesloaddir}/openrevo.conf
%{_modprobedir}/openrevo.conf
%{_datadir}/applications/openrevo.desktop
%config(noreplace) %{_sysconfdir}/xdg/autostart/openrevo.desktop
%{_datadir}/icons/hicolor/scalable/apps/openrevo.svg
%{_usrsrc}/openrevo-drivers-%{drv_version}
%dir %{_sharedstatedir}/openrevo

%changelog
* Mon Dec 21 2026 AbyssMoon <7919805+AbyssMoon@users.noreply.github.com> - 0.4.3-1
- WUJIE 15X PRO 在任意 BIOS 和 EC 下支持三种模式，交流与电池供电功耗实测

* Mon Dec 21 2026 AbyssMoon <7919805+AbyssMoon@users.noreply.github.com> - 0.4.2-1
- KUANGSHI X6xx57TW 的性能模式，充电上限不可用时保护配置

* Mon Dec 21 2026 AbyssMoon <7919805+AbyssMoon@users.noreply.github.com> - 0.4.1-1
- 15X PRO 在 BIOS N.1.20MRO17 下默认提供三种模式

* Sat Dec 19 2026 AbyssMoon <7919805+AbyssMoon@users.noreply.github.com> - 0.4.0-1
- 15X PRO 试验性模式、DKMS 诊断与 GCC 选择

* Thu Oct 29 2026 AbyssMoon <7919805+AbyssMoon@users.noreply.github.com> - 0.3.0-1
- 「电池」页与 openrevo status 中的电池循环次数和 EC 充电电压

* Thu Oct 29 2026 AbyssMoon <7919805+AbyssMoon@users.noreply.github.com> - 0.2.0-1
- 充电配置在 100 / 80 / 60% 时停止充电，自定义上限使用 openrevo limit
- 风扇全速，键盘背光（亮度与颜色）
- 关机时 USB 供电，接通充电器时自动开机
- 更新时守护进程在模块重新加载期间停止
- tuxedo-drivers 4.25.0，带充电上限补丁（4.25.0.2）

* Wed Oct 28 2026 AbyssMoon <7919805+AbyssMoon@users.noreply.github.com> - 0.1.0-1
- 首个版本：性能模式、充电配置、Fn Lock
- 通过 DKMS 提供带 MECHREVO WUJIE 15X 补丁的 tuxedo-drivers 4.25.0
