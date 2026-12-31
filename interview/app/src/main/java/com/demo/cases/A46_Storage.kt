package com.demo.cases

import android.content.Context
import android.database.sqlite.SQLiteDatabase
import android.database.sqlite.SQLiteOpenHelper
import com.demo.*
import java.io.File
import java.util.concurrent.CountDownLatch

/**
 * A46 SharedPreferences 与几种存储
 * 场景：保存设置时界面卡了一下；两个线程一起加 1，结果少了。
 */
class A46_Storage : CasePage() {
    class Db(context: Context) : SQLiteOpenHelper(context, "a46.db", null, 1) {
        override fun onCreate(db: SQLiteDatabase) = db.execSQL("create table orders(id integer primary key autoincrement, name text, price integer)")
        override fun onUpgrade(db: SQLiteDatabase, old: Int, new: Int) {}
    }
    private fun ms(work: () -> Unit): Double { val start = System.nanoTime(); work(); return (System.nanoTime() - start) / 1e6 }

    override fun build() {
        val context = requireContext()
        val settings = context.getSharedPreferences("a46", Context.MODE_PRIVATE)
        title("1. commit 和 apply")
        val bars = bars()
        buttons("各存 50 次" to {
            // 文件越大，每次存就越慢，因为每次都整个重写
            settings.edit().putString("big", "x".repeat(200_000)).commit()
            // ① 错：等写完文件才返回，主线程一直等着
            val commit = ms { for (i in 1..50) settings.edit().putInt("n", i).commit() }
            // ② 对：先改内存，马上返回，子线程再写文件（关键）
            val apply = ms { for (i in 1..50) settings.edit().putInt("n", i).apply() }
            bars.put("commit", commit, "主线程卡了 %.0f 毫秒".format(commit), C.red); bars.put("apply", apply, "主线程只花 %.1f 毫秒".format(apply), C.green)
            log("commit 有返回值，知道存没存成功；apply 没有。apply 也不是没代价：页面 onStop 时会等它写完，太多也会卡")
        })

        title("2. 线程安全，不等于加 1 就不会错")
        buttons("10 个线程，各加 100 次" to { work {
            for (locked in listOf(false, true)) {
                settings.edit().putInt("count", 0).commit()
                val wait = CountDownLatch(10); val lock = Any()
                repeat(10) { Thread {
                    repeat(100) {
                        // ③ 错：读和写是两步，中间可能被别人插进来
                        val add = { val old = settings.getInt("count", 0); settings.edit().putInt("count", old + 1).apply() }
                        // ④ 对：把两步锁在一起
                        if (locked) synchronized(lock) { add() } else add()
                    }
                    wait.countDown()
                }.start() }
                wait.await()
                val result = settings.getInt("count", 0)
                (if (result == 1000) ::good else ::bad)("${if (locked) "加了锁" else "没加锁"}：应该是 1000，得到 $result")
            }
        } })
        text("单次读、单次写都有锁，所以不会乱。但它不支持多个进程一起用。新项目用 DataStore 或 MMKV。")

        title("3. 存 300 个订单")
        val store = bars()
        buttons("四种存法" to { work {
            val db = Db(context).writableDatabase
            val count = 300
            db.delete("orders", null, null)
            fun insert() = db.execSQL("insert into orders(name, price) values('订单', 10)")
            fun put(name: String, time: Double, color: Int) = ui { store.put(name, time, "%.0f 毫秒".format(time), color) }
            put("文件，一次写完", ms { File(context.filesDir, "a46.txt").writeText((1..count).joinToString("\n") { "$it,订单,10" }) }, C.blue)
            put("SharedPreferences", ms { settings.edit().apply { for (i in 1..count) putString("o$i", "订单,10") }.commit() }, C.blue)
            // ⑤ 一条条存，每条都写一次文件
            put("数据库，一条条存", ms { repeat(count) { insert() } }, C.red)
            db.delete("orders", null, null)
            // ⑥ 放进一个事务：只在最后写一次文件（关键）
            put("数据库，放进一个事务", ms { db.beginTransaction(); try { repeat(count) { insert() }; db.setTransactionSuccessful() } finally { db.endTransaction() } }, C.green)
            // ⑦ 数据库能直接算总数
            val found = db.rawQuery("select count(*), sum(price) from orders", null).use { it.moveToFirst(); "${it.getInt(0)} 条，一共 ${it.getInt(1)} 元" }
            log("数据库能直接统计：$found。文件和 SharedPreferences 要自己一条条算")
            db.close(); settings.edit().clear().commit()
        } })
        text("怎么选：设置项用 SharedPreferences / DataStore；大段内容、图片用文件；要查找、排序、统计的用数据库（Room）；给别的 App 用 ContentProvider；换手机还要在的，存服务器。")
    }
}
