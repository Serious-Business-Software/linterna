// The App Store half of a Linterna game, written by the project generator. Change the generator's copy,
// devtools/src/LinternaServices.swift, rather than this file.
//
// The game finds this class by name and passes it one line of JSON for each request (store::bridge); each answer goes
// back the same way. The rules (the ledger, finishing, what a player owns) are all in Rust.

import Foundation
import StoreKit
import os
#if os(iOS)
import UIKit
#else
import AppKit
#endif

@objc(LinternaServices)
public final class LinternaServices: NSObject, Sendable {
    private let reply = OSAllocatedUnfairLock<(@Sendable (NSString) -> Void)?>(initialState: nil)

    /// Keeps `reply` for every answer, and listens for purchases made or changed outside the game's own requests.
    @objc public func start(_ reply: @escaping @Sendable (NSString) -> Void) {
        self.reply.withLock { $0 = reply }
        Task { @MainActor in
            for await result in Transaction.updates {
                await self.take(result)
            }
        }
    }

    @objc public func send(_ message: NSString) {
        let data = Data((message as String).utf8)
        let value = try? JSONSerialization.jsonObject(with: data, options: .fragmentsAllowed)
        let name = value as? String
        let object = value as? [String: Any]
        let products = object?["products"] as? [String]
        let buy = object?["buy"] as? String
        let finish = object?["finish"] as? String
        Task { @MainActor in
            if let products { await self.list(products) }
            if let buy { await self.buy(buy) }
            if let finish { await self.finish(finish) }
            switch name {
            case "refresh": await self.refresh()
            case "restore": await self.restore()
            case "manage": await self.manage()
            default: break
            }
        }
    }

    private func say(_ message: Any) {
        guard let data = try? JSONSerialization.data(withJSONObject: message),
              let line = String(data: data, encoding: .utf8)
        else { return }
        reply.withLock { $0 }?(line as NSString)
    }

    private func ended(_ product: String?, _ outcome: String) {
        var body = ["outcome": outcome]
        body["product"] = product
        say(["ended": body])
    }

    /// The name the ledger knows a purchase by. Xcode's test store numbers purchases from 0 again once they are
    /// deleted, which the ledger would take for one it has already delivered, so there the date is added.
    private func name(_ transaction: Transaction) -> String {
        if transaction.environment == .xcode {
            return "\(transaction.id)-\(Int(transaction.purchaseDate.timeIntervalSince1970 * 1000))"
        }
        return String(transaction.id)
    }

    private func bought(_ transaction: Transaction) {
        say(["bought": [
            "product": transaction.productID,
            "transaction": name(transaction),
            "quantity": transaction.purchasedQuantity,
        ]])
    }

    private func isRenewal(_ transaction: Transaction) -> Bool {
        guard transaction.productType == .autoRenewable else { return false }
        if #available(iOS 17, macOS 14, *) { return transaction.reason == .renewal }
        return transaction.originalID != transaction.id
    }

    /// A purchase the store delivers on its own: one that was left unfinished, approved later, renewed or refunded.
    /// Only transactions StoreKit has verified count.
    private func take(_ result: VerificationResult<Transaction>) async {
        guard case .verified(let transaction) = result else { return }
        if transaction.revocationDate != nil {
            say(["refunded": name(transaction)])
            await owned()
        } else if transaction.isUpgraded {
            // A higher level replaced it, so it is never granted.
            await transaction.finish()
            await owned()
        } else if let expiry = transaction.expirationDate, expiry < Date() {
            // Over before the game saw it, so never granted. A billing grace period still shows in what is owned.
            await transaction.finish()
            await owned()
        } else if isRenewal(transaction) {
            // Nothing to record: what is owned says it.
            await transaction.finish()
            await owned()
        } else {
            bought(transaction)
        }
    }

    private func list(_ ids: [String]) async {
        do {
            let products = try await Product.products(for: ids)
            say(["products": products.map {
                ["product": $0.id, "title": $0.displayName, "price": $0.displayPrice]
            }])
        } catch {
            say(["unavailable": "\(error)"])
        }
    }

    private func owned() async {
        var owned: [String] = []
        for await result in Transaction.currentEntitlements {
            if case .verified(let transaction) = result, transaction.revocationDate == nil {
                owned.append(transaction.productID)
            }
        }
        say(["owned": owned])
    }

    /// What is owned now, then every purchase still to be finished. Never asks the player to sign in.
    private func refresh() async {
        await owned()
        for await result in Transaction.unfinished {
            await take(result)
        }
    }

    private func buy(_ id: String) async {
        do {
            guard let product = try await Product.products(for: [id]).first else {
                return ended(id, "failed")
            }
            switch try await product.purchase() {
            case .success(.verified(let transaction)):
                bought(transaction)
                // A downgrade can hand back what is already held, which does not end this request.
                if transaction.productID != id { ended(id, "pending") }
            case .userCancelled: ended(id, "cancelled")
            case .pending: ended(id, "pending")
            default: ended(id, "failed")
            }
        } catch StoreKitError.userCancelled {
            ended(id, "cancelled")
        } catch StoreKitError.networkError, StoreKitError.notAvailableInStorefront,
            Product.PurchaseError.productUnavailable, Product.PurchaseError.purchaseNotAllowed {
            ended(id, "unavailable")
        } catch {
            ended(id, "failed")
        }
    }

    /// The only call that may ask for the player's password, so it follows a tap on Restore and nothing else.
    private func restore() async {
        do {
            try await AppStore.sync()
            await refresh()
            ended(nil, "restored")
        } catch StoreKitError.userCancelled {
            ended(nil, "cancelled")
        } catch {
            ended(nil, "failed")
        }
    }

    @MainActor private func manage() async {
        #if os(iOS)
        let scenes = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }
        if let scene = scenes.first(where: { $0.activationState == .foregroundActive }) {
            try? await AppStore.showManageSubscriptions(in: scene)
            await owned()
        }
        #else
        if let page = URL(string: "https://apps.apple.com/account/subscriptions") {
            NSWorkspace.shared.open(page)
        }
        #endif
    }

    /// Finishes the purchase of this name, if the store still holds it, and says so either way.
    private func finish(_ id: String) async {
        for await result in Transaction.unfinished {
            if case .verified(let transaction) = result, name(transaction) == id {
                await transaction.finish()
            }
        }
        say(["finished": id])
    }
}
