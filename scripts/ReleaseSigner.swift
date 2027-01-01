// Runs only on the release Mac. This helper never ships with the suite.
// Use a stable Developer ID code requirement so the login Keychain can
// recognize subsequent builds. Only the public verification key leaves it.
import CryptoKit
import Foundation
import Security

@main
enum ReleaseSigner {
  static let team = "3ML6V62AF5"
  static let query: [String: Any] = [
    kSecClass as String: kSecClassGenericPassword,
    kSecAttrService as String: "studio.neural.hub.release.attestation.v1",
    kSecAttrAccount as String: team,
  ]
  static func fail(_ message: String) -> Never {
    FileHandle.standardError.write(Data((message + "\n").utf8))
    exit(1)
  }

  static func key(bootstrap: Bool) throws -> Curve25519.Signing.PrivateKey {
    var search = query
    search[kSecReturnData as String] = true
    var item: CFTypeRef?
    let status = SecItemCopyMatching(search as CFDictionary, &item)
    if status == errSecSuccess, let bytes = item as? Data {
      return try Curve25519.Signing.PrivateKey(rawRepresentation: bytes)
    }
    guard status == errSecItemNotFound && bootstrap else {
      fail("Release signing key unavailable (\(status)). Check the signing Mac and login Keychain.")
    }
    let created = Curve25519.Signing.PrivateKey()
    var insert = query
    insert[kSecAttrLabel as String] = "Neural Creative Suite release registration"
    insert[kSecValueData as String] = created.rawRepresentation
    let result = SecItemAdd(insert as CFDictionary, nil)
    guard result == errSecSuccess else { fail("Could not save the release key (\(result)).") }
    return created
  }

  static func hex(_ data: some Sequence<UInt8>) -> String {
    data.map { String(format: "%02x", $0) }.joined()
  }

  static func run(_ executable: String, _ arguments: [String]) throws {
    let job = Process()
    job.executableURL = URL(fileURLWithPath: executable)
    job.arguments = arguments
    job.standardOutput = FileHandle.nullDevice
    job.environment = ["PATH": "/usr/bin:/bin:/usr/sbin:/sbin"]
    try job.run()
    job.waitUntilExit()
    guard job.terminationReason == .exit, job.terminationStatus == 0 else {
      fail("Release input failed validation.")
    }
  }

  // Sign the exact *final* ZIP, after the outer installer has an Apple ticket.
  // Metadata comes from its sealed resources, never from the release website.
  static func publish(_ role: String, tag: String, archive: URL) throws {
    guard let product = Product(rawValue: role),
      tag.range(of: #"\Av[0-9]{1,9}(\.[0-9]{1,9}){2}\z"#, options: .regularExpression) != nil
    else { fail("Invalid product or tag.") }
    let fm = FileManager.default
    let work = fm.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    try fm.createDirectory(
      at: work, withIntermediateDirectories: false, attributes: [.posixPermissions: 0o700])
    defer { try? fm.removeItem(at: work) }
    let hash = try SetupFiles.digest(archive)
    try run("/usr/bin/ditto", ["-x", "-k", archive.path, work.path])
    let app = work.appendingPathComponent("Installers/Install " + product.file)
    try SetupFiles.verify(app, identifier: product.installerIdentifier)
    try run("/usr/bin/xcrun", ["stapler", "validate", app.path])
    try run("/usr/sbin/spctl", ["--assess", "--type", "execute", app.path])
    let install = try Package.read(app.appendingPathComponent("Contents/Resources"))
    let item = install.primary
    let name = product.name.replacingOccurrences(of: " ", with: "-")
    guard let info = NSDictionary(contentsOf: app.appendingPathComponent("Contents/Info.plist")),
      let minimum = info["LSMinimumSystemVersion"] as? String, item.product == product,
      let size = try archive.resourceValues(forKeys: [.fileSizeKey]).fileSize,
      size > 0, size <= 1_500_000_000,
      archive.lastPathComponent == "Install-\(name)-\(item.version)-macOS-arm64.zip",
      try SetupFiles.digest(archive) == hash
    else { fail("Unexpected installer metadata or archive.") }
    let message =
      "NeuralHub-Mac-Archive-v1\n\(role)\n\(item.version)\n\(item.build)\n\(minimum)\n\(install.hub.version)\n\(install.hub.build)\narm64\n\(tag)\n\(size)\n\(hash)\n"
    let signer = try key(bootstrap: false)
    guard hex(signer.publicKey.rawRepresentation) == SetupChannel.publicKey else {
      fail("Wrong release key.")
    }
    let row: [String: Any] = [
      "product": role, "version": item.version, "build": item.build,
      "minimumMacOS": minimum, "hubVersion": install.hub.version, "hubBuild": install.hub.build,
      "architecture": "arm64", "tag": tag, "bytes": size,
      "sha256": hash, "proof": try hex(signer.signature(for: Data(message.utf8))),
    ]
    print(
      String(
        decoding: try JSONSerialization.data(withJSONObject: row, options: [.sortedKeys]),
        as: UTF8.self))
  }

  static func main() throws {
    let args = CommandLine.arguments
    #if SUITE_DESKTOP_PUBLISHER
      if args.count == 4, args[1] == "desktop" {
        return try signDesktop(os: args[2], directory: URL(fileURLWithPath: args[3]))
      }
    #endif
    if args.count == 2, ["init", "public-key"].contains(args[1]) {
      print(try hex(key(bootstrap: args[1] == "init").publicKey.rawRepresentation))
      return
    }
    if args.count == 5, args[1] == "archive" {
      return try publish(args[2], tag: args[3], archive: URL(fileURLWithPath: args[4]))
    }
    guard args.count == 6, args[1] == "authorize",
      let product = Product.allCases.first(where: { $0.binaries[args[2]] != nil }),
      let exe = product.binaries[args[2]],
      args[3].range(
        of: #"\A[0-9]{1,9}(\.[0-9]{1,9}){2}\+[0-9]{1,9}\z"#, options: .regularExpression) != nil
    else {
      fail("Expected init | public-key | authorize ROLE SDK APP SHA256 | archive PRODUCT TAG ZIP")
    }
    let name = product.file
    let identifier = product.identifier(for: args[2])
    let app = URL(fileURLWithPath: args[4]).resolvingSymlinksInPath()
    let file = app.appendingPathComponent("Contents/MacOS/" + exe)
    guard app.lastPathComponent == name, file.resolvingSymlinksInPath().path == file.path else {
      fail("Unexpected executable path.")
    }
    let rule = SetupChannel.requirement + " and identifier \"\(identifier)\""
    try SetupFiles.verify(app, identifier: product.identifier)
    try run("/usr/bin/codesign", ["--verify", "--strict", "-R=" + rule, file.path])
    try run("/usr/bin/xcrun", ["stapler", "validate", app.path])
    let digest = hex(SHA256.hash(data: try Data(contentsOf: file, options: .mappedIfSafe)))
    guard digest == args[5] else { fail("Executable changed before signing.") }
    let signer = try key(bootstrap: false)
    guard hex(signer.publicKey.rawRepresentation) == SetupChannel.publicKey else {
      fail("Wrong release key.")
    }
    let relative = name + "/Contents/MacOS/" + exe
    let message =
      "NeuralHub-Role-v1\n\(args[2])\n\(relative)\n\(digest)\n\(args[3])@\(identifier)\n"
    print(try hex(signer.signature(for: Data(message.utf8))))
  }
}
