package com.demo.cases

import android.content.ContentProvider
import android.content.ContentValues
import android.database.ContentObserver
import android.database.Cursor
import android.database.MatrixCursor
import android.net.Uri
import android.os.Process
import com.demo.*

/**
 * A07 ContentProvider、ContentResolver、ContentObserver
 * 场景：另一个 App（这里用另一个进程代替）存着订单，我要能查、能加，它变了还要通知我。
 */
class A07_Provider : CasePage() {
    private val uri = Uri.parse("content://com.demo.orders/list")

    override fun build() {
        // 关键：只和 Resolver 说话，由它按网址去找是哪个 Provider
        val resolver = requireContext().contentResolver
        val shown = requireContext().label("", 14f).apply { background = round(android.graphics.Color.WHITE); setPadding(12.dp, 10.dp, 12.dp, 10.dp) }

        fun query() {
            val rows = ArrayList<String>()
            // 关键：Cursor 用完要关，写 use 就会自动关
            resolver.query(uri, null, null, null, null)?.use { cursor ->
                while (cursor.moveToNext()) rows += "${cursor.getInt(0)}. ${cursor.getString(1)}（存在进程 ${cursor.getInt(2)}）"
            }
            shown.text = if (rows.isEmpty()) "还没有订单" else rows.joinToString("\n")
        }

        val observer = object : ContentObserver(main) {
            // ③ 收到通知，自己再查一次
            override fun onChange(self: Boolean, changed: Uri?) { good("Observer 收到通知：$changed 变了，重新查一次"); query() }
        }
        resolver.registerContentObserver(uri, true, observer)
        onClose { resolver.unregisterContentObserver(observer) }

        text("我的进程号：${Process.myPid()}")
        // ① 查询：经过 Resolver，到另一个进程去拿
        buttons("查询" to { val start = System.nanoTime(); query(); log("查询用时 ${(System.nanoTime() - start) / 1000} 微秒") },
            // ② 加一条：这里不刷新，等通知
            "加一条" to { log("insert，自己不刷新，等通知"); resolver.insert(uri, ContentValues().apply { put("name", "订单 ${System.currentTimeMillis() % 10000}") }) },
            "全部删除" to { log("delete"); resolver.delete(uri, null, null) })
        add(shown)
        text("三个的关系：Provider 是仓库，Resolver 是跑腿的，Observer 是订了“到货通知”的人。\n进程号不一样，说明数据真的在另一个进程里，中间靠 Binder 传。")
        query()
    }
}

/** 在清单里写了 android:process=":orders"，所以跑在单独的进程里 */
class OrderProvider : ContentProvider() {
    // 真实项目里是数据库
    private val orders = ArrayList<String>()
    override fun onCreate() = true
    override fun getType(uri: Uri) = "vnd.android.cursor.dir/order"

    @Synchronized override fun query(uri: Uri, columns: Array<String>?, where: String?, args: Array<String>?, sort: String?): Cursor =
        MatrixCursor(arrayOf("id", "name", "pid")).apply { orders.forEachIndexed { i, name -> addRow(arrayOf<Any>(i + 1, name, Process.myPid())) } }

    // 在 Binder 线程里执行，可能同时来好几个，要加锁
    @Synchronized override fun insert(uri: Uri, values: ContentValues?): Uri {
        orders += values?.getAsString("name") ?: ""
        // 关键：不写这句，Observer 收不到
        context!!.contentResolver.notifyChange(uri, null)
        return uri
    }

    @Synchronized override fun delete(uri: Uri, where: String?, args: Array<String>?): Int = orders.size.also { orders.clear(); context!!.contentResolver.notifyChange(uri, null) }
    override fun update(uri: Uri, values: ContentValues?, where: String?, args: Array<String>?) = 0
}
