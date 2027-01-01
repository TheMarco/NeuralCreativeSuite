# Audacity Studio desktop notices

Audacity Studio is built on Audacity. See **Audacity.txt** for the Audacity license and documentation terms. This folder accompanies the desktop editions of Audacity Studio 0.6.0 for Windows and Ubuntu. The exact editor revision is recorded under **Source** in the installer.

- **Engine.txt** contains copyright notices and license terms for dependencies of the audio engine, including Nyquist and XLISP, PFFFT, PortAudio, wxWidgets, codecs and Steinberg SDK components. These editions use the GPLv3 option for the dual-licensed Steinberg SDKs. The inventory covers both build configurations. Some dependencies apply only to one system or build step.
- **Sources.json** records the [Muse dependency recipes](https://github.com/musescore/muse_deps/tree/bf433c8f4f6f9d9897aa78d9fddcb2bbd02e42dc) revision, original source locations and SHA-256 hashes, plus the Subversion location for Nyquist r331. The editor repository includes the engine build scripts and pins the recipe submodule.
- The engine uses the shared **Qt Core 6.10.1** library from The Qt Company Ltd. and other contributors under the GNU Lesser General Public License, version 3. See **LGPL-3.0-only.txt**, **GPL-3.0-only.txt** and the third-party acknowledgements in **QtCore.txt**. [Qt Base source](https://download.qt.io/archive/qt/6.10/6.10.1/submodules/qtbase-everywhere-src-6.10.1.tar.xz) is available separately. The Ubuntu package also includes ICU 73 libraries. See **ICU.txt**.
- The stem separation worker carries additional notices in **engine/stems/_internal/notices** and the ONNX Runtime directory. On Linux, look under **lib/Audacity Studio** first.

The editor and library sources can be built separately. To work with modified libraries, keep a separate development copy of the editor and its engine. Modifying a signed installation invalidates its Hub registration checks. No model weights are in this package.
