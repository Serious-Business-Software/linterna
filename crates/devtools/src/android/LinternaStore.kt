package {ID}

import android.app.Activity
import android.content.ActivityNotFoundException
import android.content.Intent
import android.net.Uri
import com.android.billingclient.api.AcknowledgePurchaseParams
import com.android.billingclient.api.BillingClient
import com.android.billingclient.api.BillingClient.BillingResponseCode
import com.android.billingclient.api.BillingClient.ProductType
import com.android.billingclient.api.BillingClientStateListener
import com.android.billingclient.api.BillingFlowParams
import com.android.billingclient.api.BillingFlowParams.ProductDetailsParams
import com.android.billingclient.api.BillingFlowParams.ProductDetailsParams.SubscriptionProductReplacementParams
import com.android.billingclient.api.BillingFlowParams.ProductDetailsParams.SubscriptionProductReplacementParams.ReplacementMode
import com.android.billingclient.api.BillingFlowParams.SubscriptionUpdateParams
import com.android.billingclient.api.BillingResult
import com.android.billingclient.api.ConsumeParams
import com.android.billingclient.api.PendingPurchasesParams
import com.android.billingclient.api.ProductDetails
import com.android.billingclient.api.Purchase
import com.android.billingclient.api.PurchasesUpdatedListener
import com.android.billingclient.api.QueryProductDetailsParams
import com.android.billingclient.api.QueryPurchasesParams
import org.json.JSONArray
import org.json.JSONObject
import org.json.JSONTokener

// The Google Play half of the game's store, written by `cargo xtask android`. Change the generator's copy,
// devtools/src/android/LinternaStore.kt, rather than this file.
//
// The Rust side passes it one line of JSON for each request (store::bridge, with a catalog); each answer goes back the
// same way through `say`. The rules (the ledger, finishing, what a player owns) are all in Rust. The library may call
// back on any thread, so every callback first moves to the main one.
class LinternaStore(private val activity: Activity, private val say: (String) -> Unit) :
    LinternaService, PurchasesUpdatedListener {

    private class Sold(val kind: String, val group: String?)

    private val client = BillingClient.newBuilder(activity)
        .setListener(this)
        .enablePendingPurchases(PendingPurchasesParams.newBuilder().enableOneTimeProducts().build())
        .enableAutoServiceReconnection()
        .build()
    private var connected = false
    private var connecting = false
    private var closed = false
    private val waiting = ArrayList<() -> Unit>()

    private var catalog = emptyMap<String, Sold>()
    /** Everything Google last said the player has, pending and suspended ones too. */
    private var held = emptyList<Purchase>()
    /** Counts the news of purchases, so that a list asked for before one is asked for again. */
    private var news = 0
    private var buying: String? = null

    override fun take(message: String) {
        val request = JSONTokener(message).nextValue()
        if (request is JSONObject) {
            request.optJSONArray("catalog")?.let { known(it) }
            if (request.has("buy")) whenConnected { buy(request.getString("buy")) }
            if (request.has("finish")) whenConnected { finish(request.getString("finish")) }
            return
        }
        when (request) {
            "refresh" -> whenConnected { refresh {} }
            "restore" -> whenConnected {
                refresh { worked -> ended(null, if (worked) "restored" else "failed") }
            }
            "manage" -> manage(null)
        }
    }

    override fun close() {
        closed = true
        client.endConnection()
    }

    private fun post(work: () -> Unit) = activity.runOnUiThread { if (!closed) work() }

    private fun tell(key: String, value: Any) = say(JSONObject().put(key, value).toString())

    private fun ended(product: String?, outcome: String) =
        tell("ended", JSONObject().putOpt("product", product).put("outcome", outcome))

    /** Runs `work` once Google Play answers, which the library sees to by itself after the first time. */
    private fun whenConnected(work: () -> Unit) {
        if (connected) return work()
        waiting.add(work)
        if (connecting) return
        connecting = true
        client.startConnection(object : BillingClientStateListener {
            override fun onBillingSetupFinished(result: BillingResult) = post {
                connecting = false
                val works = waiting.toList()
                waiting.clear()
                if (result.responseCode == BillingResponseCode.OK) {
                    connected = true
                    works.forEach { it() }
                } else if (!connected) {
                    // The Rust side asks again later.
                    tell("unavailable", reason(result))
                }
            }

            override fun onBillingServiceDisconnected() = Unit
        })
    }

    private fun reason(result: BillingResult) = "BillingResponseCode ${result.responseCode}"

    // What is sold

    private fun known(products: JSONArray) {
        catalog = (0 until products.length()).map { products.getJSONObject(it) }.associate {
            it.getString("product") to Sold(it.getString("kind"), it.optString("group").ifEmpty { null })
        }
        whenConnected {
            details(catalog.keys) { result, found ->
                if (result.responseCode != BillingResponseCode.OK) {
                    tell("unavailable", reason(result))
                } else {
                    val listed = JSONArray()
                    for (product in found) {
                        val price = price(product) ?: continue
                        listed.put(
                            JSONObject().put("product", product.productId).put("title", product.name)
                                .put("price", price)
                        )
                    }
                    tell("products", listed)
                }
            }
        }
    }

    private fun type(product: String) =
        if (catalog[product]?.kind == "subscription") ProductType.SUBS else ProductType.INAPP

    /** What Google knows of `products`. Each type is asked for on its own; one failure is the answer to all. */
    private fun details(products: Collection<String>, then: (BillingResult, List<ProductDetails>) -> Unit) {
        val asked = products.groupBy { type(it) }.toList()
        val found = ArrayList<ProductDetails>()
        fun next(at: Int, last: BillingResult) {
            if (at == asked.size || last.responseCode != BillingResponseCode.OK) return then(last, found)
            val (type, ids) = asked[at]
            val list = ids.map {
                QueryProductDetailsParams.Product.newBuilder().setProductId(it).setProductType(type).build()
            }
            val params = QueryProductDetailsParams.newBuilder().setProductList(list).build()
            client.queryProductDetailsAsync(params) { result, answer ->
                post {
                    if (result.responseCode == BillingResponseCode.OK) found.addAll(answer.productDetailsList)
                    next(at + 1, result)
                }
            }
        }
        next(0, ok())
    }

    private fun ok() = BillingResult.newBuilder().setResponseCode(BillingResponseCode.OK).build()

    private fun offer(product: ProductDetails) =
        product.oneTimePurchaseOfferDetailsList?.firstOrNull() ?: product.oneTimePurchaseOfferDetails

    /** The plain plan of a subscription, without a trial or an introductory price. */
    private fun plan(product: ProductDetails) =
        product.subscriptionOfferDetails?.firstOrNull { it.offerId == null }

    private fun price(product: ProductDetails): String? =
        if (product.productType == ProductType.SUBS) {
            plan(product)?.pricingPhases?.pricingPhaseList?.lastOrNull()?.formattedPrice
        } else {
            offer(product)?.formattedPrice
        }

    // What is owned

    /** Asks Google what the player has. A type that fails leaves everything as it was. */
    private fun query(then: (Boolean) -> Unit) {
        val types = catalog.keys.map { type(it) }.distinct()
        val asked = news
        val found = ArrayList<Purchase>()
        fun next(at: Int) {
            if (at == types.size) {
                // A purchase that was made meanwhile may be missing from the list.
                if (news != asked) return query(then)
                held = found
                return then(true)
            }
            val params = QueryPurchasesParams.newBuilder().setProductType(types[at])
            if (types[at] == ProductType.SUBS) params.includeSuspendedSubscriptions(true)
            client.queryPurchasesAsync(params.build()) { result, purchases ->
                post {
                    if (result.responseCode == BillingResponseCode.OK) {
                        found.addAll(purchases)
                        next(at + 1)
                    } else {
                        then(false)
                    }
                }
            }
        }
        next(0)
    }

    private fun refresh(then: (Boolean) -> Unit) = query { worked ->
        if (worked) tellHeld()
        then(worked)
    }

    /** Whether `purchase` gives the player anything now: it is paid for, and not suspended for a failed payment. */
    private fun counts(purchase: Purchase) =
        purchase.purchaseState == Purchase.PurchaseState.PURCHASED && !purchase.isSuspended

    /** Every purchase still to be finished, and then what is owned. */
    private fun tellHeld() {
        val owned = JSONArray()
        for (purchase in held.filter { counts(it) }) {
            bought(purchase)
            for (item in purchase.productsList) {
                if (catalog[item.productId]?.kind in listOf("unlock", "subscription")) owned.put(item.productId)
            }
        }
        tell("owned", owned)
    }

    /** Says `bought` for what is not finished: a consumable is gone once it is, and anything else acknowledged. */
    private fun bought(purchase: Purchase) {
        for (item in purchase.productsList) {
            val use = catalog[item.productId]?.kind == "consumable"
            if (!use && purchase.isAcknowledged) continue
            val how = if (use) USE else KEEP
            tell(
                "bought",
                JSONObject().put("product", item.productId).put("transaction", how + purchase.purchaseToken)
                    .put("quantity", item.quantity)
            )
        }
    }

    // Buying

    private fun buy(id: String) {
        val group = catalog[id]?.group
        val rivals = if (group == null) emptyList() else held.filter { purchase ->
            purchase.productsList.any { catalog[it.productId]?.group == group }
        }
        if (rivals.any { it.isSuspended }) {
            // Its payment can be put right there. Another one beside it would make the player pay for both.
            manage(rivals.first { it.isSuspended }.productsList.first().productId)
            return ended(id, "failed")
        }
        // Asked for again each time, since Google may refuse old details.
        details(listOf(id)) { result, found ->
            val product = found.firstOrNull()
            if (product == null) {
                val listed = result.responseCode == BillingResponseCode.OK
                return@details ended(id, if (listed) "failed" else outcome(result))
            }
            val old = rivals.firstOrNull { held -> counts(held) && held.productsList.none { it.productId == id } }
            val flow = flow(product, old)
            buying = id
            val opened = client.launchBillingFlow(activity, flow)
            if (opened.responseCode != BillingResponseCode.OK) stopped(opened)
        }
    }

    /** The purchase screen of `product`, in place of the subscription `old` if there is one. */
    private fun flow(product: ProductDetails, old: Purchase?): BillingFlowParams {
        val item = ProductDetailsParams.newBuilder().setProductDetails(product)
        val token = if (product.productType == ProductType.SUBS) plan(product)?.offerToken else offer(product)?.offerToken
        if (!token.isNullOrEmpty()) item.setOfferToken(token)
        val flow = BillingFlowParams.newBuilder()
        if (old != null) {
            item.setSubscriptionProductReplacementParams(
                SubscriptionProductReplacementParams.newBuilder()
                    .setOldProductId(old.productsList.first().productId)
                    .setReplacementMode(ReplacementMode.WITH_TIME_PRORATION)
                    .build()
            )
            flow.setSubscriptionUpdateParams(
                SubscriptionUpdateParams.newBuilder().setOldPurchaseToken(old.purchaseToken).build()
            )
        }
        return flow.setProductDetailsParamsList(listOf(item.build())).build()
    }

    override fun onPurchasesUpdated(result: BillingResult, purchases: List<Purchase>?) = post {
        news += 1
        if (result.responseCode != BillingResponseCode.OK) return@post stopped(result)
        for (purchase in purchases.orEmpty()) {
            val ours = purchase.productsList.any { it.productId == buying }
            if (counts(purchase)) {
                bought(purchase)
            } else if (ours) {
                ended(buying, "pending")
            }
            if (ours) buying = null
        }
        val unheard = if (purchases.isNullOrEmpty()) buying else null
        if (unheard != null) buying = null
        // A subscription that was replaced is no longer owned.
        refresh { if (unheard != null) ended(unheard, "failed") }
    }

    /** The purchase under way ended without one. */
    private fun stopped(result: BillingResult) {
        val product = buying ?: return
        buying = null
        if (result.responseCode == BillingResponseCode.ITEM_ALREADY_OWNED) {
            refresh { ended(product, "failed") }
        } else {
            ended(product, outcome(result))
        }
    }

    private fun outcome(result: BillingResult) = when (result.responseCode) {
        BillingResponseCode.USER_CANCELED -> "cancelled"
        BillingResponseCode.NETWORK_ERROR, BillingResponseCode.SERVICE_UNAVAILABLE,
        BillingResponseCode.SERVICE_DISCONNECTED, BillingResponseCode.BILLING_UNAVAILABLE,
        BillingResponseCode.ITEM_UNAVAILABLE -> "unavailable"
        else -> "failed"
    }

    // Finishing

    private fun finish(transaction: String) {
        val use = transaction.startsWith(USE)
        val token = transaction.removePrefix(if (use) USE else KEEP)
        if (!use && held.any { it.purchaseToken == token && it.isAcknowledged }) {
            return tell("finished", transaction)
        }
        fun answer(result: BillingResult) = post {
            when (result.responseCode) {
                BillingResponseCode.OK -> tell("finished", transaction)
                BillingResponseCode.ITEM_NOT_OWNED -> query { worked ->
                    // Google may answer from an old list, so only a new one without the purchase counts.
                    if (worked && held.none { it.purchaseToken == token }) {
                        tell(if (use) "finished" else "refunded", transaction)
                        tellHeld()
                    }
                }
                // Anything else is tried again by the Rust side.
                else -> Unit
            }
        }
        if (use) {
            val params = ConsumeParams.newBuilder().setPurchaseToken(token).build()
            client.consumeAsync(params) { result, _ -> answer(result) }
        } else {
            val params = AcknowledgePurchaseParams.newBuilder().setPurchaseToken(token).build()
            client.acknowledgePurchase(params) { result -> answer(result) }
        }
    }

    /** Opens Google's page for the app's subscriptions, or for one of them. */
    private fun manage(product: String?) {
        val page = Uri.parse("https://play.google.com/store/account/subscriptions").buildUpon()
            .appendQueryParameter("package", activity.packageName)
        if (product != null) page.appendQueryParameter("sku", product)
        try {
            activity.startActivity(Intent(Intent.ACTION_VIEW, page.build()))
        } catch (e: ActivityNotFoundException) {
            // Neither Google Play nor a browser: there is nothing to open.
        }
    }

    private companion object {
        /** How a purchase is finished is kept in its name, so that a later session knows it too. */
        const val USE = "use:"
        const val KEEP = "keep:"
    }
}
