import AppKit
import Foundation

// Take the opposite side of the launch lease before replacing a bundle.
// The lock follows the inode during rename and works across Mac accounts.
final class AppReplacement {
  private var files = [FileHandle]()

  func reserve(_ product: Product, at bundle: URL) throws {
    guard try SetupFiles.present(bundle) else { return }
    let binary = bundle.appendingPathComponent("Contents/MacOS/" + product.executable)
    let fd = open(binary.path, O_RDONLY | O_CLOEXEC | O_NOFOLLOW | O_NONBLOCK)
    var info = stat()
    guard fd >= 0, fstat(fd, &info) == 0, info.st_mode & S_IFMT == S_IFREG,
          flock(fd, LOCK_EX | LOCK_NB) == 0 else {
      if fd >= 0 { close(fd) }
      throw SetupError("Setup can’t replace \(product.name). Quit it in every Mac account, then try again.")
    }
    files.append(FileHandle(fileDescriptor: fd, closeOnDealloc: true))
  }
}

// All destinations are derived from a fixed product name inside the managed
// suite folder. A journal must never supply a path to delete, move, or launch.
struct InstallTransaction: Codable {
  struct Change: Codable {
    let product: Product
    let old: UInt64?
    let staged: UInt64
  }

  let previous: Enrollment
  let next: Enrollment
  let changes: [Change]
  static let filename = "Transaction.json"
  static let interrupted = SetupError(
    "An earlier installation was interrupted. Run setup again to recover it.")

  static func fileID(_ path: URL) throws -> UInt64? {
    guard try SetupFiles.present(path) else { return nil }
    var info = stat()
    guard lstat(path.path, &info) == 0 else { throw interrupted }
    return UInt64(info.st_ino)
  }

  static func ensureClosed(_ product: Product, _ urls: [URL]) throws {
    let paths = Set(urls.map(\.path))
    let running = NSRunningApplication.runningApplications(withBundleIdentifier: product.identifier)
    guard
      !running.contains(where: { app in
        guard let url = app.bundleURL else { return false }
        return paths.contains(url.path) || paths.contains(SetupFiles.canonical(url)?.path ?? "")
      })
    else { throw SetupError("Quit \(product.name) and try again.") }
  }

  static func pending(in locations: InstallLocations) throws -> [URL] {
    let base = locations.applications
    if try !SetupFiles.present(base) { return [] }
    return try FileManager.default.contentsOfDirectory(at: base, includingPropertiesForKeys: nil)
      .filter { url in
        let name = url.lastPathComponent
        guard name.hasPrefix(".setup-"), UUID(uuidString: String(name.dropFirst(7))) != nil else {
          return false
        }
        try locations.check(url, create: false)
        return try SetupFiles.present(url.appendingPathComponent(filename))
      }
  }

  static func load(_ work: URL) throws -> Self {
    let data = try Data(contentsOf: work.appendingPathComponent(filename))
    let transaction = try JSONDecoder().decode(Self.self, from: data)
    guard Set(transaction.changes.map(\.product)).count == transaction.changes.count,
      transaction.previous.domain == SetupChannel.domain, transaction.next.domain == SetupChannel.domain
    else {
      throw interrupted
    }
    return transaction
  }

  func save(_ work: URL) throws {
    try JSONEncoder().encode(self).write(
      to: work.appendingPathComponent(Self.filename), options: .atomic)
  }

  // If registration was published, the paired apps are installed. Otherwise
  // restore prior bundles in reverse order. This can itself be interrupted.
  func recover(in locations: InstallLocations, work: URL) throws {
    let current = try Enrollment.load(locations.enrollment)
    let base = locations.applications
    let fm = FileManager.default
    let committed = try changes.allSatisfy { change in
      try Self.fileID(base.appendingPathComponent(change.product.file)) == change.staged
    }
    if current == next && committed {
      for change in changes where change.old != nil {
        try Self.ensureClosed(
          change.product, [work.appendingPathComponent("previous-" + change.product.file)])
      }
      return
    }
    // A manual re-registration must not be silently reversed. Compare only
    // the roles owned by this transaction, so unrelated app changes survive.
    let roles = Set(changes.flatMap { $0.product.binaries.keys })
    guard
      current.builds.filter({ roles.contains($0.role) })
        == previous.builds.filter({ roles.contains($0.role) })
    else { throw Self.interrupted }
    for change in changes.reversed() {
      let target = base.appendingPathComponent(change.product.file)
      let backup = work.appendingPathComponent("previous-" + change.product.file)
      let saved = try Self.fileID(backup)
      var installed = try Self.fileID(target)
      if let saved {
        guard saved == change.old else { throw Self.interrupted }
      } else if let old = change.old {
        guard installed == old else { throw Self.interrupted }
        continue
      }
      if installed == change.staged {
        try Self.ensureClosed(change.product, [target])
        try fm.moveItem(
          at: target, to: work.appendingPathComponent("unused-" + change.product.file))
        installed = nil
      }
      if saved != nil {
        guard installed == nil else { throw Self.interrupted }
        try fm.moveItem(at: backup, to: target)
      }
    }
  }
}
