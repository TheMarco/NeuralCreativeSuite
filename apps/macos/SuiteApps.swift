import Accessibility
import AppKit
import SwiftUI

struct UpdateBanner: View {
  let model: Model
  @State private var announced = Set<String>()

  var body: some View {
    let apps = model.apps
    let offers = apps.reminders.visible(apps.offers)
    if let first = offers.first, apps.installing == nil {
      let title = offers.count == 1
        ? first.title + " is available"
        : (offers.contains { $0.product == .hub }
          ? "Neural Hub and \(offers.count - 1) " + (offers.count == 2 ? "editor have updates" : "editors have updates")
          : "\(offers.count) editor updates are available")
      HStack(spacing: 12) {
        Image(systemName: "arrow.down.circle.fill").font(.title2)
          .foregroundStyle(StudioTheme.accent).accessibilityHidden(true)
        VStack(alignment: .leading, spacing: 3) {
          Text(title).font(.headline)
          Text(model.page == .apps ? "Choose Update below to review the installer." : "Update to get the latest fixes.")
            .font(.callout).foregroundStyle(StudioTheme.secondary)
        }.fixedSize(horizontal: false, vertical: true)
        Spacer(minLength: 0)
        Button("Remind Me Tomorrow") { apps.reminders.remindTomorrow(offers); announced = [] }
          .buttonStyle(StudioAction())
          .accessibilityIdentifier("updates.later")
        if model.page != .apps {
          Button(offers.count == 1 ? "Review Update" : "Review Updates") {
            model.go(.apps)
          }.buttonStyle(StudioAction(primary: true))
            .accessibilityIdentifier("updates.review")
        }
      }.padding(.horizontal, 18).padding(.vertical, 12)
        .background(StudioTheme.accent.opacity(0.10))
        .accessibilityElement(children: .contain)
        .onChange(of: model.modalPresented || apps.busy ? [] : offers.map(\.key), initial: true) {
          _, keys in
          guard !announced.isSuperset(of: keys) else { return }
          announced.formUnion(keys)
          AccessibilityNotification.Announcement(title + ". Review in Apps.").post()
        }
    }
  }
}

struct SuiteApps: View {
  let model: Model
  @Bindable var apps: ManageApps
  @State private var offlineDownload: LibraryEntry?

  var body: some View {
    GeometryReader { frame in
      content(compact: frame.size.height < 595)
    }
    .task { await apps.refresh() }
    .alert(item: $offlineDownload) { row in
      Alert(
        title: Text("Download \(row.product.name)?"),
        message: Text(
          "Turn off Offline Mode to download this installer from GitHub. Hub will stay online until you turn Offline Mode back on in Settings. You can also use a local kit from Choose Folder."
        ),
        primaryButton: .default(Text("Turn Off Offline Mode and Download")) {
          Task {
            await model.write("settings.set", ["offline": false])
            if model.connected && !model.snapshot.offline { apps.downloadInstaller(row) }
          }
        }, secondaryButton: .cancel())
    }
    .onReceive(NotificationCenter.default.publisher(for: NSApplication.didBecomeActiveNotification))
    { _ in
      apps.refreshIfChanged()
    }
  }

  private func content(compact: Bool) -> some View {
    VStack(alignment: .leading, spacing: 0) {
      HStack(spacing: 12) {
        StudioHeading("Your apps", "Install, open and update the editors on this Mac.")
        Spacer()
        if apps.checking {
          ProgressView().controlSize(.small)
          Text("Checking…").font(StudioTheme.controlFont).foregroundStyle(StudioTheme.secondary)
        }
      }.padding(.horizontal, 21).padding(.vertical, compact ? 10 : 17)
      StudioRule()
      ScrollView {
        VStack(alignment: .leading, spacing: 14) {
          if let text = apps.message, !apps.checking, apps.installing == nil {
            Label(text, systemImage: apps.problem ? "exclamationmark.triangle" : "info.circle")
              .font(.callout).foregroundStyle(
                apps.problem ? StudioTheme.pending : StudioTheme.secondary
              )
              .textSelection(.enabled).fixedSize(horizontal: false, vertical: true)
          }
          StudioSection("Neural Creative Suite") {
            let editors = apps.offers.contains { $0.product == .hub }
              ? [Editor.manager] + Editor.suite : Editor.suite + [.manager]
            ForEach(editors) { editor in
              if editor != editors.first { StudioRule() }
              row(editor, product: editor == .manager ? .hub : editor.product, compact: compact)
            }
          }
          folder
        }.padding(.horizontal, 20).padding(.vertical, compact ? 12 : 20)
      }
    }
  }

  private var folder: some View {
    HStack(spacing: 12) {
      Image(systemName: "folder").font(.system(size: 19)).foregroundStyle(StudioTheme.secondary)
      VStack(alignment: .leading, spacing: 4) {
        Text("Offline installers").font(StudioTheme.titleFont)
        if let folder = apps.catalog?.folder, apps.catalog?.hasPackages == true {
          Button {
            NSWorkspace.shared.open(folder)
          } label: {
            Text(
              folder.deletingLastPathComponent().lastPathComponent + " / "
                + folder.lastPathComponent
            )
            .lineLimit(1).truncationMode(.middle)
            .font(StudioTheme.controlFont).foregroundStyle(StudioTheme.secondary)
          }.buttonStyle(.plain).help("Show in Finder — " + folder.path)
        } else {
          Text(
            apps.catalog?.folder == nil
              ? "If you have the complete kit, choose its Installers folder."
              : "The installers have moved. Choose their new folder."
          )
          .font(.callout).foregroundStyle(StudioTheme.secondary)
          .fixedSize(horizontal: false, vertical: true)
        }
      }
      Spacer(minLength: 8)
      Button(apps.catalog?.hasPackages == true ? "Change Folder…" : "Choose Folder…") {
        apps.chooseFolder()
      }.buttonStyle(StudioAction()).disabled(apps.busy).accessibilityIdentifier("apps.folder")
    }.padding(.horizontal, 13).padding(.vertical, 3)
  }

  private func get(_ row: LibraryEntry) {
    if model.snapshot.offline { offlineDownload = row } else { apps.downloadInstaller(row) }
  }

  private func summary(_ editor: Editor) -> String {
    switch editor {
    case .chroma: "Photo and image editing"
    case .vektor: "Vector illustration"
    case .audacity: "Audio recording and mixing"
    case .ovp: "Video editing"
    case .manager: "Shared connections and manuals"
    }
  }

  @ViewBuilder private func row(_ editor: Editor, product: Product, compact: Bool) -> some View {
    let entry = apps.catalog?.entries.first(where: { $0.product == product })
    HStack(spacing: 12) {
      Group {
        if editor == .manager {
          Image(nsImage: NSApp.applicationIconImage).resizable().interpolation(.high)
        } else if let icon = editor.suiteIcon {
          Image(nsImage: icon).resizable().interpolation(.high)
        } else {
          Image(systemName: editor.symbol).resizable().scaledToFit()
            .foregroundStyle(StudioTheme.accent).padding(8)
        }
      }.frame(width: compact ? 41 : 46, height: compact ? 41 : 46).accessibilityHidden(true)
      VStack(alignment: .leading, spacing: 4) {
        Text(editor.name).font(.system(size: 14, weight: .semibold)).lineLimit(1)
        Text(summary(editor)).foregroundStyle(StudioTheme.secondary)
          .font(StudioTheme.controlFont).lineLimit(2)
        if let issue = entry?.issue {
          Text(issue).foregroundStyle(StudioTheme.pending).font(.callout)
            .fixedSize(horizontal: false, vertical: true)
        }
      }
      Spacer(minLength: 0)
      if let entry {
        if apps.installing == product {
          ProgressView().controlSize(.small)
          Text(apps.progress).font(.callout).lineLimit(2)
          Button("Cancel") { apps.cancel() }.buttonStyle(StudioAction()).disabled(!apps.canCancel)
        } else {
          actions(entry, editor: editor).disabled(apps.busy)
        }
      }
    }
    .padding(.horizontal, 15).padding(.vertical, compact ? 8 : 12)
    .frame(maxWidth: .infinity, minHeight: compact ? 61 : 71, alignment: .leading)
    .accessibilityElement(children: .contain)
  }

  @ViewBuilder private func actions(_ row: LibraryEntry, editor: Editor) -> some View {
    let local = row.installer
    let remote = apps.published[row.product]
    let needsInstall = row.installed == nil || row.update
    let incompatible = local.map { !SuiteInstaller.supported($0.minimum) } == true
    let onlineNewer =
      remote?.isNewer(than: row.installed) == true
      && (incompatible || remote?.isNewer(than: local?.version) == true)
    let next = apps.offers.first { $0.product == row.product }?.version
    if let version = row.installed {
      VStack(alignment: .trailing, spacing: 3) {
        Text(version.label(comparedTo: next))
          .foregroundStyle(StudioTheme.secondary)
        if let next {
          Text("→ " + next.label(comparedTo: version)).foregroundStyle(StudioTheme.active)
        } else if row.rebuild {
          Text("Different copy").foregroundStyle(StudioTheme.secondary)
        }
      }.monospacedDigit().font(StudioTheme.controlFont)
    } else if let local {
      Text(local.version.version).font(StudioTheme.controlFont)
        .monospacedDigit().foregroundStyle(StudioTheme.secondary)
    }
    if let remote, onlineNewer && remote.proof == nil {
      Link(destination: remote.page) {
        Label("View \(remote.version)", systemImage: "arrow.up.right")
      }.help("Open this release on GitHub").buttonStyle(StudioAction())
    }
    if let remote, onlineNewer, !SuiteInstaller.supported(remote.minimumMacOS), local == nil {
      Text("Needs macOS \(remote.minimumMacOS)").font(StudioTheme.controlFont)
        .foregroundStyle(StudioTheme.pending)
      if row.installed != nil && editor != .manager {
        OpenEditorButton(model: model, editor: editor, compact: true)
      }
    } else if onlineNewer && remote?.proof != nil && SetupChannel.domain == "stable"
      && row.issue == nil
      && remote.map({ SuiteInstaller.supported($0.minimumMacOS) }) == true
    {
      Button(row.installed == nil ? "Install…" : "Update…") { get(row) }
        .buttonStyle(StudioAction(primary: true))
        .accessibilityIdentifier("apps.install." + editor.id)
    } else if row.installed != nil && editor != .manager && (row.issue != nil || incompatible) {
      OpenEditorButton(model: model, editor: editor, compact: true)
    } else if row.issue != nil {
      Button("Choose Kit…") { apps.chooseFolder(for: row.product) }
        .buttonStyle(StudioAction())
    } else if needsInstall, let local, incompatible {
      Text("Needs macOS \(local.minimum)").font(StudioTheme.controlFont)
        .foregroundStyle(StudioTheme.pending)
    } else if needsInstall, editor != .manager, local?.package.needsNewHubInstaller == true {
      Button("Update Hub first…") { apps.prepare(row) }
        .buttonStyle(StudioAction()).help("Update Neural Hub before installing this editor.")
    } else if needsInstall && (editor != .manager || local != nil) {
      Button {
        #if SUITE_DISTRIBUTION
          if local == nil { get(row) } else { apps.prepare(row) }
        #else
          apps.prepare(row)
        #endif
      } label: {
        Text(
          row.rebuild ? "Reinstall" : row.update ? "Update" : local == nil ? "Install…" : "Install"
        ).frame(minWidth: 55)
      }.buttonStyle(StudioAction(primary: true))
        .accessibilityLabel(
          (row.rebuild ? "Reinstall " : row.update ? "Update " : "Install ") + editor.name
        )
        .accessibilityIdentifier("apps.install." + editor.id)
    } else if editor == .manager {
      Label("Running", systemImage: "checkmark.circle")
        .foregroundStyle(StudioTheme.active).font(StudioTheme.controlFont).frame(minWidth: 77)
    } else {
      OpenEditorButton(model: model, editor: editor, compact: true)
    }
  }
}

struct AppReview: View {
  let review: ManageApps.Review
  let model: Model
  var body: some View {
    let name = review.id.name
    let isHub = review.id == .hub
    VStack(alignment: .leading, spacing: 15) {
      Text("\(review.action) \(name)?").font(.title2.bold())
      if let target = review.newLocation {
        Text(
          "Your current copy will stay in place. Open the new copy at \((target.path as NSString).abbreviatingWithTildeInPath) after setup."
        )
        .fixedSize(horizontal: false, vertical: true)
      }
      if review.installed == review.installer.version {
        Text("The kit contains different files with the same version and build number.")
          .fixedSize(horizontal: false, vertical: true)
      }
      Text(
        isHub
          ? "The installer will open and Neural Hub will quit. Closing Hub ends your provider sessions. Setup asks the background service to close when idle."
          : review.installed == nil
            ? "This installs \(name) for your Mac account. It will use the copy of Neural Hub already running."
            : "Save your work and quit \(name) before updating. The other editors will stay in place."
      )
      .fixedSize(horizontal: false, vertical: true)
      VStack(alignment: .leading, spacing: 7) {
        Text(
          "Version \(review.installer.version.version) · Build \(review.installer.version.build)"
        )
        .font(StudioTheme.titleFont)
        Text(
          review.download == nil
            ? (review.installer.url.path as NSString).abbreviatingWithTildeInPath
            : "Downloaded from TheMarco/NeuralCreativeSuite on GitHub"
        )
        .textSelection(.enabled).fixedSize(horizontal: false, vertical: true)
        .foregroundStyle(StudioTheme.secondary).font(.callout)
      }.padding(12).frame(maxWidth: .infinity, alignment: .leading)
        .background(StudioTheme.well, in: RoundedRectangle(cornerRadius: 6))
      Text(SetupChannel.review)
        .font(.callout).foregroundStyle(StudioTheme.secondary).fixedSize(
          horizontal: false, vertical: true)
      HStack {
        Spacer()
        Button("Cancel") { model.installerReview = nil }.keyboardShortcut(.cancelAction)
          .buttonStyle(StudioAction())
        Button(isHub ? "Open Installer and Quit Hub" : review.action) {
          model.confirmInstall(review)
        }
        .buttonStyle(StudioAction(primary: true)).keyboardShortcut(.defaultAction)
        .accessibilityIdentifier("apps.confirm")
      }
    }.padding(24).frame(width: 460)
  }
}
