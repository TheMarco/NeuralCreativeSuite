import AppKit
import Foundation

/// The broker owns the ZIP until the manager closes the transfer. Keep the
/// verified installer alive through the confirmation sheet and install task.
final class DownloadedInstaller {
  let installer: SuiteInstaller
  private let directory: URL
  private var handedOff = false

  private init(_ installer: SuiteInstaller, directory: URL) {
    self.installer = installer
    self.directory = directory
  }

  func keepUntilQuit() { handedOff = true }

  // After a Hub update the installer has to outlive this process. Reclaim
  // handoffs on a later launch, but leave an open installer alone.
  @MainActor static func cleanHandoffs() {
    let running = NSWorkspace.shared.runningApplications.compactMap { app in
      app.bundleURL.flatMap { SetupFiles.canonical($0)?.path }
    }
    Task.detached(priority: .utility) {
      let fm = FileManager.default
      guard let base = SetupFiles.canonical(fm.temporaryDirectory),
        let children = try? fm.contentsOfDirectory(at: base, includingPropertiesForKeys: nil)
      else { return }
      let prefix = ".suite-download-"
      for directory in children where directory.lastPathComponent.hasPrefix(prefix) {
        var info = stat()
        guard UUID(uuidString: String(directory.lastPathComponent.dropFirst(prefix.count))) != nil,
          lstat(directory.path, &info) == 0, info.st_mode & S_IFMT == S_IFDIR,
          info.st_uid == geteuid(), info.st_mode & 0o077 == 0,
          time(nil) - info.st_mtimespec.tv_sec > 3600,
          !running.contains(where: { $0.hasPrefix(directory.path + "/") })
        else { continue }
        try? fm.removeItem(at: directory)
      }
    }
  }

  deinit {
    if !handedOff {
      let url = directory
      DispatchQueue.global(qos: .utility).async { try? FileManager.default.removeItem(at: url) }
    }
  }

  private struct Progress: Decodable {
    let bytes: Int
    let archive: String?
  }

  @MainActor
  static func downloadInstaller(
    _ release: PublishedApps.Release, profile: URL, status: (String) -> Void
  )
    async throws -> DownloadedInstaller
  {
    let broker = Broker()
    guard let bytes = release.bytes, bytes > 0,
      let params = try JSONSerialization.jsonObject(with: JSONEncoder().encode(release))
        as? [String: Any]
    else { throw PublishedApps.invalid }
    let _: Ack = try await broker.call("updates.download", params)
    do {
      while true {
        try Task.checkCancellation()
        let current: Progress = try await broker.call("updates.progress")
        guard 0...bytes ~= current.bytes else { throw PublishedApps.invalid }
        if let path = current.archive {
          status("Verifying…")
          let job = Task.detached(priority: .userInitiated) {
            try extract(release, path: path, profile: profile)
          }
          let result = try await withTaskCancellationHandler {
            try await job.value
          } onCancel: {
            job.cancel()
          }
          let _: Ack? = try? await broker.call("updates.close")
          return result
        }
        status("Downloading \(current.bytes * 100 / bytes)%")
        try await Task.sleep(nanoseconds: 350_000_000)
      }
    } catch {
      let _: Ack? = try? await broker.call("updates.close")
      throw error
    }
  }

  private static func extract(_ release: PublishedApps.Release, path: String, profile: URL)
    throws -> DownloadedInstaller
  {
    let fm = FileManager.default
    let archive = URL(fileURLWithPath: path)
    let invalid = SetupError(
      "Hub couldn’t verify the downloaded installer. Try downloading it again.")
    guard SetupFiles.canonical(archive)?.path == path,
      archive.deletingLastPathComponent().path == profile.path,
      archive.lastPathComponent.hasPrefix(".installer-"), archive.pathExtension == "zip",
      try archive.resourceValues(forKeys: [.isRegularFileKey, .fileSizeKey]).isRegularFile == true,
      try archive.resourceValues(forKeys: [.fileSizeKey]).fileSize == release.bytes,
      try SetupFiles.digest(archive) == release.sha256,
      let base = SetupFiles.canonical(fm.temporaryDirectory)
    else { throw invalid }
    let directory = base.appendingPathComponent(".suite-download-" + UUID().uuidString)
    try fm.createDirectory(
      at: directory, withIntermediateDirectories: false,
      attributes: [.posixPermissions: 0o700])
    do {
      try SetupFiles.run(
        "/usr/bin/ditto", ["-x", "-k", archive.path, directory.path],
        failure: "Couldn’t unpack the installer. Check your available disk space.")
      let folder = try AppLibrary.localDirectory(directory)
      guard let installer = try SuiteInstaller.read(release.product, from: folder),
        installer.version == (try SuiteVersion(release.version, release.build)),
        installer.package.hub.version == release.hubVersion,
        installer.package.hub.build == release.hubBuild,
        installer.minimum == release.minimumMacOS
      else { throw invalid }
      try installer.verifyForUse()
      try SetupFiles.run(
        "/usr/sbin/spctl", ["--assess", "--type", "execute", installer.url.path],
        failure: "macOS could not verify the installer. Get a fresh copy from the suite website.")
      return DownloadedInstaller(installer, directory: directory)
    } catch {
      try? fm.removeItem(at: directory)
      throw error
    }
  }
}
