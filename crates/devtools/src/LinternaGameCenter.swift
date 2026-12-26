// The Game Center half of a Linterna game, written by the project generator. Change the generator's copy,
// devtools/src/LinternaGameCenter.swift, rather than this file.
//
// The game finds this class by name and passes it one line of JSON for each request (social::bridge); each answer goes
// back the same way. The rules (who earned what, sending again, what waits) are all in Rust. No name, player id or
// text of the system's goes into a reason, since those reach the developer's log.

import Foundation
import GameKit
import os
#if os(iOS)
import UIKit
private typealias Screen = UIViewController
#else
import AppKit
private typealias Screen = NSViewController
#endif

@objc(LinternaGameCenter)
public final class LinternaGameCenter: NSObject, Sendable {
    @objc public func start(_ reply: @escaping @Sendable (NSString) -> Void) {
        DispatchQueue.main.async { MainActor.assumeIsolated { Desk.shared.reply = reply } }
    }

    @objc public func send(_ message: NSString) {
        let data = Data((message as String).utf8)
        DispatchQueue.main.async { MainActor.assumeIsolated { Desk.shared.take(data) } }
    }
}

private struct Request: Decodable {
    struct Achievement: Decodable {
        let ticket: Int, player: String, id: String, progress: Int, target: Int, done: Bool
    }
    struct Score: Decodable {
        let ticket: Int, player: String, table: String, score: Int
    }
    struct Show: Decodable {
        let screen: String, table: String?
    }
    struct Load: Decodable {
        let ticket: Int, list: String, table: String?
    }
    let achievement: Achievement?
    let score: Score?
    let show: Show?
    let load: Load?
}

/// Everything happens on the main thread, where Game Center's screens must be shown.
@MainActor
private final class Desk: NSObject, GKGameCenterControllerDelegate {
    static let shared = Desk()

    var reply: (@Sendable (NSString) -> Void)?
    private var started = false
    /// Apple's handler has said something. Before that, nobody signed in only means that nobody knows yet.
    private var answered = false
    /// The first sign-in screen is shown as Apple asks; a later one waits for the game's button.
    private var offered = false
    private var held: Screen?
    private var error: GKError.Code?
    private var signingIn = false
    #if os(macOS)
    private var parent: NSViewController?
    #endif

    private var player: GKLocalPlayer { GKLocalPlayer.local }
    private var seesFriends: Bool {
        Bundle.main.object(forInfoDictionaryKey: "NSGKFriendListUsageDescription") != nil
    }

    func take(_ data: Data) {
        let name = try? JSONDecoder().decode(String.self, from: data)
        let request = try? JSONDecoder().decode(Request.self, from: data)
        switch name {
        case "start": start()
        case "sign_in": signIn()
        default: break
        }
        if let sent = request?.achievement { Task { await report(sent) } }
        if let sent = request?.score { Task { await submit(sent) } }
        if let show = request?.show { self.show(show) }
        if let load = request?.load { Task { await self.load(load) } }
    }

    private func say(_ message: Any) {
        guard let data = try? JSONSerialization.data(withJSONObject: message, options: .fragmentsAllowed),
              let line = String(data: data, encoding: .utf8)
        else { return }
        reply?(line as NSString)
    }

    private func ended(_ asked: String, _ outcome: String) {
        say(["ended": ["asked": asked, "outcome": outcome]])
    }

    // MARK: The player

    private func start() {
        if started {
            // A change of account made in Settings takes a moment to be seen after the game comes back.
            Task {
                try? await Task.sleep(for: .seconds(1))
                sayPlayer()
            }
            return
        }
        started = true
        NotificationCenter.default.addObserver(
            self, selector: #selector(playerChanged), name: .GKPlayerAuthenticationDidChangeNotificationName,
            object: nil)
        player.authenticateHandler = { @Sendable screen, error in
            let code = (error as? GKError)?.code ?? (error == nil ? nil : .unknown)
            DispatchQueue.main.async { MainActor.assumeIsolated { Desk.shared.heard(screen, code) } }
        }
    }

    @objc nonisolated private func playerChanged() {
        DispatchQueue.main.async { MainActor.assumeIsolated { Desk.shared.sayPlayer() } }
    }

    private func heard(_ screen: Screen?, _ code: GKError.Code?) {
        answered = true
        error = code
        if let screen {
            if offered || !present(screen) { held = screen }
            offered = true
        } else {
            held = nil
            endSignIn()
        }
        sayPlayer()
    }

    private func sayPlayer() {
        guard answered || player.isAuthenticated else { return }
        if player.isAuthenticated {
            if player.scopedIDsArePersistent() {
                say(["player": ["key": player.gamePlayerID, "name": player.displayName]])
            } else {
                say("guest")
            }
        } else if let error, [.gameUnrecognized, .notSupported].contains(error) {
            say(["unavailable": reason(error)])
        } else {
            say("signed_out")
        }
    }

    private func signIn() {
        if player.isAuthenticated {
            ended("sign_in", player.scopedIDsArePersistent() ? "done" : "unavailable")
        } else if let screen = held {
            signingIn = true
            held = nil
            if !present(screen) {
                signingIn = false
                held = screen
                ended("sign_in", "failed")
            }
        } else if let error, [.communicationsFailure, .connectionTimeout].contains(error) {
            ended("sign_in", "failed")
        } else {
            // Apple has no call for asking again.
            ended("sign_in", "in_settings")
        }
    }

    private func endSignIn() {
        guard signingIn else { return }
        signingIn = false
        ended("sign_in", player.isAuthenticated ? "done" : "cancelled")
    }

    // MARK: Screens

    /// Puts a screen over the game and says so until it is gone. False when the game has no window to put it on.
    private func present(_ screen: Screen) -> Bool {
        #if os(iOS)
        let scenes = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }
        let windows = scenes.flatMap(\.windows)
        guard var top = (windows.first(where: \.isKeyWindow) ?? windows.first)?.rootViewController else { return false }
        while let next = top.presentedViewController { top = next }
        top.present(screen, animated: true)
        #else
        guard let window = NSApp.keyWindow ?? NSApp.mainWindow ?? NSApp.windows.first(where: \.isVisible),
              let view = window.contentView
        else { return false }
        if let screen = screen as? NSViewController & GKViewController {
            GKDialogController.shared().parentWindow = window
            guard GKDialogController.shared().present(screen) else { return false }
        } else {
            let parent = NSViewController()
            parent.view = view
            self.parent = parent
            parent.presentAsSheet(screen)
        }
        #endif
        say(["covered": true])
        Task {
            // Looked at rather than waited for: a screen that closed without a word would leave the game standing.
            repeat { try? await Task.sleep(for: .seconds(1)) } while isUp(screen)
            say(["covered": false])
            endSignIn()
        }
        return true
    }

    private func isUp(_ screen: Screen) -> Bool {
        #if os(iOS)
        return screen.presentingViewController != nil || screen.viewIfLoaded?.window != nil
        #else
        return screen.isViewLoaded && screen.view.window?.isVisible == true
        #endif
    }

    nonisolated func gameCenterViewControllerDidFinish(_ screen: GKGameCenterViewController) {
        MainActor.assumeIsolated {
            #if os(iOS)
            screen.dismiss(animated: true)
            #else
            GKDialogController.shared().dismiss(screen)
            #endif
        }
    }

    private func show(_ asked: Request.Show) {
        guard player.isAuthenticated else { return ended("show", "unavailable") }
        let screen: GKGameCenterViewController
        switch asked.screen {
        case "boards": screen = GKGameCenterViewController(state: .leaderboards)
        case "achievements": screen = GKGameCenterViewController(state: .achievements)
        case "board":
            let id = boardId(asked.table ?? "")
            screen = GKGameCenterViewController(leaderboardID: id, playerScope: .global, timeScope: .allTime)
        case "friends":
            guard #available(iOS 26, macOS 26, *) else { return ended("show", "unavailable") }
            GKAccessPoint.shared.triggerForFriending {}
            return ended("show", "done")
        default: return ended("show", "unavailable")
        }
        screen.gameCenterDelegate = self
        ended("show", present(screen) ? "done" : "failed")
    }

    // MARK: What was earned

    private func achievementId(_ id: String) -> String { linternaAchievementIds[id] ?? id }
    private func boardId(_ table: String) -> String { linternaBoardIds[table] ?? table }

    private func isPlaying(_ key: String) -> Bool {
        player.isAuthenticated && player.scopedIDsArePersistent() && player.gamePlayerID == key
    }

    private func report(_ sent: Request.Achievement) async {
        guard isPlaying(sent.player) else { return later(sent.ticket, "another player") }
        let achievement = GKAchievement(identifier: achievementId(sent.id), player: player)
        let part = sent.target > 0 ? sent.progress * 100 / sent.target : 0
        achievement.percentComplete = sent.done ? 100 : Double(min(max(part, 0), 99))
        achievement.showsCompletionBanner = false
        do {
            try await GKAchievement.report([achievement])
            say(["taken": sent.ticket])
        } catch {
            failed(sent.ticket, error)
        }
    }

    private func submit(_ sent: Request.Score) async {
        guard isPlaying(sent.player) else { return later(sent.ticket, "another player") }
        do {
            try await GKLeaderboard.submitScore(
                sent.score, context: 0, player: player, leaderboardIDs: [boardId(sent.table)])
            say(["taken": sent.ticket])
        } catch {
            failed(sent.ticket, error)
        }
    }

    private func later(_ ticket: Int, _ why: String) {
        say(["later": ["ticket": ticket, "why": why] as [String: Any]])
    }

    private func failed(_ ticket: Int, _ error: any Error) {
        let code = (error as? GKError)?.code
        if let code, [.gameUnrecognized, .notSupported, .invalidParameter].contains(code) {
            say(["refused": ["ticket": ticket, "why": reason(code)] as [String: Any]])
        } else if let code {
            later(ticket, reason(code))
        } else {
            later(ticket, "error \((error as NSError).code)")
        }
    }

    private func reason(_ code: GKError.Code) -> String { "GKError \(code.rawValue)" }

    // MARK: Lists

    private func load(_ asked: Request.Load) async {
        func none(_ outcome: String) {
            say(["no_rows": ["ticket": asked.ticket, "outcome": outcome] as [String: Any]])
        }
        func list(_ rows: [[String: Any]]) {
            say(["rows": ["ticket": asked.ticket, "rows": rows] as [String: Any]])
        }
        guard player.isAuthenticated else { return none("unavailable") }
        let friends = asked.list == "friends" || asked.list == "friend_list"
        guard !friends || seesFriends else { return none("unavailable") }
        do {
            if asked.list == "friend_list" {
                let friends = try await player.loadFriends()
                return list(friends.prefix(25).map { ["name": $0.displayName] })
            }
            let id = boardId(asked.table ?? "")
            guard let board = try await GKLeaderboard.loadLeaderboards(IDs: [id]).first else {
                return none("failed")
            }
            let scope: GKLeaderboard.PlayerScope = friends ? .friendsOnly : .global
            var first = 1
            if asked.list == "around" {
                let (own, _, _) = try await board.loadEntries(
                    for: scope, timeScope: .allTime, range: NSRange(location: 1, length: 1))
                first = max(1, (own?.rank ?? 1) - 12)
            }
            let (own, entries, _) = try await board.loadEntries(
                for: scope, timeScope: .allTime, range: NSRange(location: first, length: 25))
            list(entries.map { entry -> [String: Any] in
                [
                    "rank": "\(entry.rank)", "name": entry.player.displayName, "score": entry.formattedScore,
                    "you": entry.rank == own?.rank && entry.player.gamePlayerID == own?.player.gamePlayerID,
                ]
            })
        } catch let error as GKError where [.friendListDenied, .friendListRestricted].contains(error.code) {
            none("denied")
        } catch let error as GKError where error.code == .friendListDescriptionMissing {
            none("unavailable")
        } catch {
            none("failed")
        }
    }
}
