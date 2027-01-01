// Companion to ReleaseSigner. Compiled only on the release Mac. There is no
// mode for signing arbitrary bytes, test packages or externally supplied feeds.
import Foundation
import CryptoKit

extension ReleaseSigner {
  static let programs = [
    "hub": "neural-manager", "ovp": "ovp-desktop", "vektor": "neuralvektor",
    "audacity": "audacity-studio-desktop", "chroma": "gimp-next-desktop",
  ]

  struct DesktopVersion: Codable {
    let version: String
    let build: UInt32
  }

  struct DesktopManifest: Encodable {
    let format = "neural-desktop-v1"
    let os: String
    let arch = "x86_64"
    let channel = "stable"
    let package: String
    let version: String
    let files: [String: String]
  }

  struct DesktopNotice: Encodable {
    let format = "neural-desktop-updates-v1"
    let os: String
    let arch = "x86_64"
    let channel = "stable"
    let packages: [String: DesktopVersion]
  }

  static func validateProgram(_ file: URL, os: String, pinned: Bool) throws {
    let data = try Data(contentsOf: file, options: .mappedIfSafe)
    guard data.count > 64 else { fail("Truncated executable.") }
    if os == "windows" {
      let pe = (0..<4).reduce(0) { $0 | Int(data[60 + $1]) << (8 * $1) }
      guard data.starts(with: [77, 90]), pe >= 64, pe + 6 <= data.count,
        data[pe...].starts(with: [80, 69, 0, 0, 0x64, 0x86])
      else { fail("Expected a Windows x64 executable.") }
    } else {
      guard data.starts(with: [127, 69, 76, 70, 2, 1]), data[18] == 62, data[19] == 0,
        FileManager.default.isExecutableFile(atPath: file.path)
      else { fail("Expected a Linux x64 executable.") }
    }
    if pinned && data.range(of: Data(SetupChannel.publicKey.utf8)) == nil {
      fail("Missing the pinned release key in \(file.lastPathComponent).")
    }
  }

  static func hashes(_ folder: URL, role: String, os: String) throws -> [String: String] {
    var files = [String: String]()
    var seen = Set<String>()
    func add(_ current: URL, prefix: String) throws {
      let fm = FileManager.default
      for file in try fm.contentsOfDirectory(at: current, includingPropertiesForKeys: nil) {
        let name = file.lastPathComponent
        let relative = prefix + name
        let values = try file.resourceValues(forKeys: [.isSymbolicLinkKey, .isRegularFileKey, .isDirectoryKey])
        guard values.isSymbolicLink == false, relative.utf8.count <= 512,
          name.range(of: #"\A[A-Za-z0-9 ._@+()-]{1,220}\z"#, options: .regularExpression) != nil,
          name.range(of: #"(?i)\A(aux|nul|con|prn|com[1-9]|lpt[1-9])(\.|\z)"#, options: .regularExpression) == nil,
          !name.hasSuffix(" "), !name.hasSuffix("."),
          ![".env", ".ssh", ".git"].contains(name.lowercased()),
          !["key", "p12", "pfx", "gguf"].contains(file.pathExtension.lowercased()),
          seen.insert(relative.lowercased()).inserted
        else { fail("Invalid distribution path \(relative).") }
        if values.isDirectory == true {
          try add(file, prefix: relative + "/")
        } else {
          guard values.isRegularFile == true, files.count < 16384 else { fail("Unexpected payload.") }
          let digest = try SetupFiles.digest(file)
          if name.lowercased().hasSuffix(".pem") {
            let prefix = os == "windows" ? "" : "lib/Audacity Studio/"
            guard role == "audacity", relative == prefix + "engine/stems/_internal/certifi/cacert.pem",
              digest == "bb92c6ac31c92f4f553bffd6bf093db02c858c23e111b0b4df9bafa3fdbe00d1"
            else { fail("Unexpected certificate bundle.") }
          }
          files[relative] = digest
        }
      }
    }
    try add(folder, prefix: "")
    return files
  }

  static func signDesktop(os: String, directory: URL) throws {
    let base = directory.resolvingSymlinksInPath()
    let versions = try JSONDecoder().decode(
      [String: DesktopVersion].self, from: Data(contentsOf: base.appendingPathComponent("versions.json")))
    guard ["linux", "windows"].contains(os), Set(versions.keys) == Set(programs.keys),
      SetupChannel.domain == "stable"
    else { fail("Expected a complete desktop release.") }
    let encoder = JSONEncoder()
    encoder.outputFormatting = [.withoutEscapingSlashes, .sortedKeys]
    var validated = [(URL, Data)]()
    let suffix = os == "windows" ? ".exe" : ""
    for (role, program) in programs {
      let package = base.appendingPathComponent("Installer/Packages/" + role)
      let payload = package.appendingPathComponent("payload")
      guard payload.resolvingSymlinksInPath().path == payload.path,
        let item = versions[role], item.build > 0,
        item.version.range(of: #"\A[0-9]{1,9}(\.[0-9]{1,9}){2}\z"#, options: .regularExpression) != nil
      else { fail("Invalid desktop version or folder.") }
      let files = try hashes(payload, role: role, os: os)
      let programs = role == "hub" ? [program, "neural-hubd", "neural-help-model"] : [program]
      for stem in programs {
        let flat = stem + suffix
        let candidates = [flat, "bin/" + flat].filter { files[$0] != nil }
        guard candidates.count == 1, candidates[0] == flat || (os == "linux" && role != "hub") else {
          fail("Missing or ambiguous \(stem).")
        }
        try validateProgram(payload.appendingPathComponent(candidates[0]), os: os, pinned: stem != "neural-help-model")
      }
      if role == "hub" {
        let launcher = base.appendingPathComponent("Installer/Install Neural Hub" + suffix)
        guard try SetupFiles.digest(launcher) == files[program + suffix] else {
          fail("The installer differs from the packaged manager.")
        }
      }
      let bytes = try encoder.encode(DesktopManifest(
        os: os, package: role, version: "\(item.version)+build.\(item.build)", files: files))
      guard bytes.count <= 8 << 20 else { fail("Manifest is too large.") }
      validated.append((package, bytes))
    }
    let signer = try key(bootstrap: false)
    guard hex(signer.publicKey.rawRepresentation) == SetupChannel.publicKey else { fail("Wrong release key.") }
    for (package, bytes) in validated {
      try bytes.write(to: package.appendingPathComponent("manifest.json"), options: .withoutOverwriting)
      try signer.signature(for: bytes).write(to: package.appendingPathComponent("manifest.sig"), options: .withoutOverwriting)
    }
    let data = try encoder.encode(DesktopNotice(os: os, packages: versions))
    let receipt = ["manifest": String(decoding: data, as: UTF8.self), "signature": try hex(signer.signature(for: data))]
    try encoder.encode(receipt).write(to: base.appendingPathComponent("notice.json"), options: .withoutOverwriting)
  }
}
