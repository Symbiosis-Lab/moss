import Foundation
import Darwin

let args = CommandLine.arguments
guard args.count == 4 else { fputs("usage: probe metadata|evict|download root file\n", stderr); exit(2) }
let mode = args[1]
let root = URL(fileURLWithPath: args[2]).standardizedFileURL.resolvingSymlinksInPath().path
let path = URL(fileURLWithPath: args[3]).standardizedFileURL.resolvingSymlinksInPath().path
let owner = try? String(contentsOfFile: root + "/.provider-check-owner", encoding: .utf8)
guard URL(fileURLWithPath: root).lastPathComponent.hasPrefix("moss-provider-check-"),
      path.hasPrefix(root + "/"),
      owner?.trimmingCharacters(in: .whitespacesAndNewlines) == URL(fileURLWithPath: root).lastPathComponent else {
    fputs("refusing a path outside the owned scratch folder\n", stderr); exit(2)
}
var st = stat()
guard lstat(path, &st) == 0, (st.st_mode & S_IFMT) == S_IFREG else { exit(2) }
let url = URL(fileURLWithPath: path)
var result: [String: Any] = ["operation": mode, "path": path, "beforeFlags": st.st_flags]
do {
    if mode == "evict" { try FileManager.default.evictUbiquitousItem(at: url) }
    else if mode == "download" { try FileManager.default.startDownloadingUbiquitousItem(at: url) }
    else if mode == "metadata" {
        let v = try url.resourceValues(forKeys: [.isUbiquitousItemKey, .ubiquitousItemIsUploadedKey, .ubiquitousItemIsUploadingKey, .ubiquitousItemDownloadingStatusKey])
        result["isUbiquitous"] = v.isUbiquitousItem
        result["isUploaded"] = v.ubiquitousItemIsUploaded
        result["isUploading"] = v.ubiquitousItemIsUploading
        result["downloadStatus"] = v.ubiquitousItemDownloadingStatus?.rawValue
    } else { exit(2) }
    result["apiSucceeded"] = true
} catch {
    let e = error as NSError
    result["apiSucceeded"] = false
    result["error"] = e.localizedDescription
    result["errorDomain"] = e.domain
    result["errorCode"] = e.code
}
if lstat(path, &st) == 0 { result["afterFlags"] = st.st_flags }
let data = try! JSONSerialization.data(withJSONObject: result, options: [.sortedKeys])
print(String(data: data, encoding: .utf8)!)
if result["apiSucceeded"] as? Bool != true { exit(1) }
