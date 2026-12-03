import CoreGraphics
import Foundation
let targetPID = Int(CommandLine.arguments.count > 1 ? CommandLine.arguments[1] : "0") ?? 0
guard let infoList = CGWindowListCopyWindowInfo(.optionAll, kCGNullWindowID) as? [[String: Any]] else { exit(1) }
for info in infoList {
    guard let pid = info[kCGWindowOwnerPID as String] as? Int, pid == targetPID else { continue }
    let num = info[kCGWindowNumber as String] as? Int ?? -1
    let name = info[kCGWindowName as String] as? String ?? ""
    let layer = info[kCGWindowLayer as String] as? Int ?? -999
    var w = 0, h = 0
    if let bounds = info[kCGWindowBounds as String] as? [String: Any] {
        w = (bounds["Width"] as? Int) ?? Int((bounds["Width"] as? Double) ?? 0)
        h = (bounds["Height"] as? Int) ?? Int((bounds["Height"] as? Double) ?? 0)
    }
    print("\(num)|\(layer)|\(w)|\(h)|\(name)")
}
