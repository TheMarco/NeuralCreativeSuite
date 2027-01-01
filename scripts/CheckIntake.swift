import Foundation
import NeuralHub

// Run with scripts/check-intake-macos.sh. No editor project or provider login is needed.
@main struct CheckIntake {
  static func main() async throws {
    for manual in HubManual.allCases {
      guard let url = await manual.localURL() else { fatalError("Missing manual for \(manual)") }
      let topic = manual == .hub ? "hub" : "\(manual.rawValue)/manual"
      let actual = try String(contentsOf: url, encoding: .utf8)
      precondition(actual == topic + "\n")
    }
    print("Found all five offline manuals in the registered Hub")
    let result = try await NeuralHub.create(["audio.wav.v1"], existing: true)
    guard let file = result.file,
      let root = ProcessInfo.processInfo.environment["NEURAL_HUB_DEV_ROOT"]
    else { fatalError("Missing isolated media") }
    let expected = URL(fileURLWithPath: root)
      .appendingPathComponent("inboxes/ovp/\(result.id)/Reference Tone.wav")
    precondition(file.resolvingSymlinksInPath() == expected.resolvingSymlinksInPath())
    let wav = try Data(contentsOf: file)
    precondition(wav.count == 96044 && wav.prefix(4) == Data("RIFF".utf8))
    let before = await NeuralHub.validateImport(result.id)
    precondition(before)
    try Data(wav.dropLast()).write(to: file, options: .atomic)
    let altered = await NeuralHub.validateImport(result.id)
    precondition(!altered)
    try wav.write(to: file, options: .atomic)
    let restored = await NeuralHub.validateImport(result.id)
    precondition(restored)
    let transaction = UUID().uuidString
    let recorded = await NeuralHub.recordImport(result.id, transaction: transaction)
    let replay = await NeuralHub.recordImport(result.id, transaction: transaction)
    let conflict = await NeuralHub.recordImport(result.id, transaction: UUID().uuidString)
    let after = await NeuralHub.validateImport(result.id)
    precondition(recorded && replay && !conflict && !after)
    do {
      _ = try await NeuralHub.create(["audio.wav.v1"], existing: true)
      fatalError("Accepted offer was redelivered")
    } catch let error as NSError {
      precondition(
        error.domain == "NeuralHub"
          && error.localizedDescription == "No media is waiting for this editor.")
    }
    print(
      "Swift intake passed · 48,000 samples, modified file rejected, one matching receipt, no redelivery"
    )
  }
}
