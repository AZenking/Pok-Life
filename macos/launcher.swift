import Foundation
import Darwin

@main
struct PokeLifeLauncher {
    static func main() {
        do {
            try launch()
        } catch {
            fputs("PokéLife launch error: \(error.localizedDescription)\n", stderr)
            exit(1)
        }
    }

    private static func launch() throws {
        let contents = Bundle.main.bundleURL.appendingPathComponent("Contents", isDirectory: true)
        let resources = contents.appendingPathComponent("Resources", isDirectory: true)
        let macos = contents.appendingPathComponent("MacOS", isDirectory: true)
        let game = resources.appendingPathComponent("Game", isDirectory: true)
        let wineRoot = resources
            .appendingPathComponent("Runtime/Wine Devel.app/Contents/Resources/wine", isDirectory: true)
        let wine = resources
            .appendingPathComponent("Runtime/Wine Devel.app/Contents/Resources/wine/bin/wine")
        let wineserver = wineRoot.appendingPathComponent("bin/wineserver")
        let gameLauncher = macos.appendingPathComponent("PokeLife-Launcher")
        let executable = game.appendingPathComponent("pokelife.exe")
        let support = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
            .appendingPathComponent("PokeLife", isDirectory: true)
        let defaultData = support.appendingPathComponent("Data", isDirectory: true)
        let defaultPrefix = support.appendingPathComponent("Wine", isDirectory: true)
        var environment = ProcessInfo.processInfo.environment
        let data = URL(fileURLWithPath: environment["POKELIFE_DATA_DIR"] ?? defaultData.path, isDirectory: true)
        let prefix = URL(fileURLWithPath: environment["WINEPREFIX"] ?? defaultPrefix.path, isDirectory: true)
        let log = URL(fileURLWithPath: environment["POKELIFE_LOG"] ?? support.appendingPathComponent("launch.log").path)

        guard FileManager.default.isExecutableFile(atPath: wine.path) else {
            throw NSError(domain: "PokéLife", code: 1, userInfo: [NSLocalizedDescriptionKey: "应用包内缺少 Wine 运行环境。"])
        }
        guard FileManager.default.fileExists(atPath: executable.path) else {
            throw NSError(domain: "PokéLife", code: 2, userInfo: [NSLocalizedDescriptionKey: "应用包内缺少 Windows 桌宠程序。"])
        }
        guard FileManager.default.isExecutableFile(atPath: gameLauncher.path) else {
            throw NSError(domain: "PokéLife", code: 3, userInfo: [NSLocalizedDescriptionKey: "应用包内缺少桌宠启动脚本。"])
        }
        try FileManager.default.createDirectory(at: support, withIntermediateDirectories: true)
        try FileManager.default.createDirectory(at: data, withIntermediateDirectories: true)
        try FileManager.default.createDirectory(at: prefix, withIntermediateDirectories: true)
        try FileManager.default.createDirectory(at: log.deletingLastPathComponent(), withIntermediateDirectories: true)
        if !FileManager.default.fileExists(atPath: log.path) {
            FileManager.default.createFile(atPath: log.path, contents: nil)
        }
        let logHandle = try FileHandle(forWritingTo: log)
        try logHandle.seekToEnd()

        environment["POKELIFE_DATA_DIR"] = data.path
        environment["POKELIFE_UI_FONT"] = environment["POKELIFE_UI_FONT"] ?? "Heiti SC"
        environment["WINEPREFIX"] = prefix.path
        environment["WINEDEBUG"] = environment["WINEDEBUG"] ?? "-all"
        environment["WINEDLLOVERRIDES"] = "mscoree,mshtml="

        let process = Process()
        process.executableURL = URL(fileURLWithPath: "/bin/bash")
        process.arguments = [gameLauncher.path]
        process.currentDirectoryURL = game
        process.environment = environment
        process.standardOutput = logHandle
        process.standardError = logHandle
        try process.run()
        process.waitUntilExit()
        let status = process.terminationStatus

        // Wine can leave its prefix-initialization helpers alive after the game exits.
        // A second launch returns after focusing the existing instance, so only stop the
        // prefix server when no PokéLife Windows process remains.
        if !Self.hasRunningGameProcess(), FileManager.default.isExecutableFile(atPath: wineserver.path) {
            let cleanup = Process()
            cleanup.executableURL = wineserver
            cleanup.arguments = ["-k"]
            cleanup.environment = environment
            cleanup.standardOutput = FileHandle.nullDevice
            cleanup.standardError = FileHandle.nullDevice
            do {
                try cleanup.run()
                cleanup.waitUntilExit()
            } catch {
                // The app has already exited; a failed cleanup must not change its status.
            }
            Self.terminateWineProcesses(in: prefix)
        }

        try logHandle.close()
        exit(status)
    }

    private static func hasRunningGameProcess() -> Bool {
        let process = Process()
        process.executableURL = URL(fileURLWithPath: "/bin/ps")
        process.arguments = ["-axo", "command="]
        let output = Pipe()
        process.standardOutput = output
        process.standardError = FileHandle.nullDevice

        do {
            try process.run()
            let data = output.fileHandleForReading.readDataToEndOfFile()
            process.waitUntilExit()
            guard process.terminationStatus == 0,
                  let listing = String(data: data, encoding: .utf8) else {
                // If process inspection fails, leave Wine alone rather than stopping a
                // possibly active instance.
                return true
            }
            return listing.localizedCaseInsensitiveContains("pokelife.exe")
        } catch {
            return true
        }
    }

    private static func terminateWineProcesses(in prefix: URL) {
        let process = Process()
        process.executableURL = URL(fileURLWithPath: "/usr/sbin/lsof")
        process.arguments = ["-a", "-d", "cwd", "-Fpn"]
        let output = Pipe()
        process.standardOutput = output
        process.standardError = FileHandle.nullDevice

        do {
            try process.run()
            let data = output.fileHandleForReading.readDataToEndOfFile()
            process.waitUntilExit()
            guard process.terminationStatus == 0,
                  let listing = String(data: data, encoding: .utf8) else {
                return
            }

            let prefixPath = prefix.standardizedFileURL.resolvingSymlinksInPath().path
            var currentPID: pid_t?
            var stalePIDs = Set<pid_t>()
            for line in listing.split(separator: "\n") {
                if line.first == "p" {
                    currentPID = pid_t(line.dropFirst())
                } else if line.first == "n",
                          let pid = currentPID,
                          pid != getpid() {
                    let path = line.dropFirst()
                    if path == Substring(prefixPath)
                        || path.hasPrefix(Substring(prefixPath + "/"))
                    {
                        stalePIDs.insert(pid)
                    }
                }
            }

            for pid in stalePIDs {
                _ = Darwin.kill(pid, SIGTERM)
            }
        } catch {
            // Leave the user's Wine processes alone if they cannot be identified safely.
        }
    }
}
