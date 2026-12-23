import Cocoa

/// Gives the openDOE server a Dock icon and a Quit command.
final class Launcher: NSObject, NSApplicationDelegate {
    let server = Process()
    let log = FileManager.default.homeDirectoryForCurrentUser.appendingPathComponent("Library/Logs/openDOE.log")
    var quitting = false

    func applicationDidFinishLaunching(_: Notification) {
        FileManager.default.createFile(atPath: log.path, contents: nil)
        // A login shell, because apps started from the Finder don't get the PATH that has the user's solvers.
        server.executableURL = URL(fileURLWithPath: "/bin/zsh")
        server.arguments = ["-lc", "exec \"$0\" --open", Bundle.main.bundlePath + "/Contents/Helpers/opendoe"]
        server.currentDirectoryURL = FileManager.default.homeDirectoryForCurrentUser
        server.standardInput = FileHandle.nullDevice
        if let file = try? FileHandle(forWritingTo: log) {
            server.standardOutput = file
            server.standardError = file
        }
        server.terminationHandler = { _ in DispatchQueue.main.async { self.ended() } }
        do { try server.run() } catch { fail(error.localizedDescription) }
    }

    func ended() {
        if quitting {
            NSApp.reply(toApplicationShouldTerminate: true)
        } else if server.terminationStatus == 0 {
            NSApp.terminate(nil)
        } else {
            fail((try? String(contentsOf: log, encoding: .utf8)) ?? "")
        }
    }

    func fail(_ text: String) {
        let alert = NSAlert()
        alert.messageText = "openDOE stopped"
        alert.informativeText = String(text.suffix(600))
        NSApp.activate(ignoringOtherApps: true)
        alert.runModal()
        NSApp.terminate(nil)
    }

    @objc func openPage() {
        let port = ProcessInfo.processInfo.environment["OPENDOE_PORT"].flatMap { UInt16($0) } ?? 4870
        NSWorkspace.shared.open(URL(string: "http://localhost:\(port)")!)
    }

    func applicationShouldHandleReopen(_: NSApplication, hasVisibleWindows _: Bool) -> Bool {
        openPage()
        return false
    }

    func applicationShouldTerminate(_: NSApplication) -> NSApplication.TerminateReply {
        guard server.isRunning else { return .terminateNow }
        quitting = true
        server.terminate()
        return .terminateLater
    }
}

let app = NSApplication.shared
let launcher = Launcher()
app.delegate = launcher
app.setActivationPolicy(.regular)
let menu = NSMenu()
menu.addItem(withTitle: "Open in Browser", action: #selector(Launcher.openPage), keyEquivalent: "o").target = launcher
menu.addItem(.separator())
menu.addItem(withTitle: "Quit openDOE", action: #selector(NSApplication.terminate(_:)), keyEquivalent: "q")
let bar = NSMenu()
bar.addItem(withTitle: "openDOE", action: nil, keyEquivalent: "").submenu = menu
app.mainMenu = bar
app.run()
