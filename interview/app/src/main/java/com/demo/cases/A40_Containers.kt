package com.demo.cases

import android.graphics.Color
import android.os.Debug
import android.util.ArrayMap
import android.util.LruCache
import android.util.SparseArray
import com.demo.*

/**
 * A40 ArrayMap、SparseArray、LruCache、内存抖动
 * 场景：用 id 找充电桩。数量少时，HashMap 是不是有点浪费？
 */
class A40_Containers : CasePage() {
    /** 这段代码在当前线程里，一共要了多少内存 */
    @Suppress("DEPRECATION")
    private fun allocated(work: () -> Unit): Double { Debug.startAllocCounting(); Debug.resetThreadAllocSize(); work(); return (Debug.getThreadAllocSize() / 1024.0).also { Debug.stopAllocCounting() } }
    private fun gcCount() = Debug.getRuntimeStat("art.gc.gc-count").toInt()
    private var sink = 0

    override fun build() {
        title("1. 装 200 个，占多少内存、找一个要多久")
        val memory = bars(); val speed = bars()
        // ① 装 200 个、装 2 万个，各比一次
        buttons("200 个" to { compareMaps(200, memory, speed) }, "2 万个" to { compareMaps(20_000, memory, speed) })
        text("HashMap 每放一个，要多建一个 Node 对象，int 还要变成 Integer。SparseArray 用两个数组，key 直接放 int，用二分查找，所以省内存。但数量变多，它查找会变慢，往中间插入还要把后面的都挪一格，HashMap 不会。所以几百个以内用它，更多用 HashMap。\n（算的是一路上要过的内存，包括变大时扔掉的旧数组。）")

        title("2. LruCache：装满了，扔掉最久没用的")
        val row = FlowLayout(requireContext())
        // 关键：最多装多少；图片缓存一般用最大内存的 1/8
        val cache = object : LruCache<String, String>(4) {
            // 每个算多大；图片要返回字节数
            // ③ 告诉它每个算多大
            override fun sizeOf(key: String, value: String) = 1
            override fun entryRemoved(evicted: Boolean, key: String, old: String, new: String?) { if (evicted) bad("装满了，扔掉 $key") }
        }
        fun show() { row.removeAllViews(); cache.snapshot().keys.forEach { row.addView(requireContext().box(it, C.blue).apply { setPadding(16.dp, 10.dp, 16.dp, 10.dp) }) } }
        // ④ 按使用的先后画出来，最左边是最久没用的
        val all = listOf("甲", "乙", "丙", "丁", "戊", "己", "庚", "辛"); var next = 0
        fun put() { val key = all[next++ % all.size]; cache.put(key, key); log("放进 $key"); show() }
        repeat(4) { cache.put(all[it], all[it]) }; next = 4
        add(row.apply { background = round(Color.WHITE); setPadding(8.dp, 8.dp, 8.dp, 8.dp); minimumHeight = 54.dp })
        text("左边是最久没用的，右边是刚用过的。")
        // ⑤ 用一下最左边的，它就挪到最右边
        buttons("用一下最左边的" to { val key = cache.snapshot().keys.first(); cache.get(key); good("用了 $key，它跑到最右边，暂时安全了"); show() }, "放一个新的" to { put() })
        text("里面就是一个 LinkedHashMap，第三个参数写 true：按使用顺序排。")
        show()

        title("3. 内存抖动：短时间创建一大堆马上就扔的对象")
        val churn = bars()
        buttons("拼 3000 段文字" to { work {
            // ⑥ 三种拼文字的办法，各要了多少内存
            for ((name, color, make) in listOf(Triple("用 + 拼", C.red) { var text = ""; for (i in 0 until 3000) text += "第 $i 个，"; text.length }, Triple("用 StringBuilder", C.green) { val text = StringBuilder(); for (i in 0 until 3000) text.append("第 ").append(i).append(" 个，"); text.length })) {
                val gc = gcCount()
                val used = allocated { sink += make() }
                val times = gcCount() - gc
                ui { churn.put(name, used, "%,.0f KB，回收了 %d 次".format(used, times), color) }
            }
            log("回收时会抢 CPU，次数多了就掉帧。onDraw 里 new Paint、循环里拼字符串，都是这种")
        } })
    }

    private fun compareMaps(count: Int, memory: Bars, speed: Bars) = work {
        fun measure(name: String, color: Int, fill: () -> Any, find: (Any) -> Unit) {
            var map: Any = fill()
            val used = allocated { map = fill() }
            val rounds = 1_500_000 / count
            // 先热身，等虚拟机编译好再计时
            repeat(rounds) { find(map) }
            val start = System.nanoTime(); repeat(rounds) { find(map) }
            val each = (System.nanoTime() - start).toDouble() / rounds / count
            ui { memory.put("$name 内存", used, "%.1f KB".format(used), color); speed.put("$name 查一次", each, "%.0f 纳秒".format(each), color) }
        }
        ui { memory.clear(); speed.clear() }
        // ② 三种容器装一样的内容
        measure("HashMap", C.red, { HashMap<Int, String>().apply { for (i in 0 until count) put(i * 7 + 1000, "桩") } }) { @Suppress("UNCHECKED_CAST") val map = it as HashMap<Int, String>; for (i in 0 until count) if (map[i * 7 + 1000] != null) sink++ }
        measure("ArrayMap", C.orange, { ArrayMap<Int, String>().apply { for (i in 0 until count) put(i * 7 + 1000, "桩") } }) { @Suppress("UNCHECKED_CAST") val map = it as ArrayMap<Int, String>; for (i in 0 until count) if (map[i * 7 + 1000] != null) sink++ }
        measure("SparseArray", C.green, { SparseArray<String>().apply { for (i in 0 until count) put(i * 7 + 1000, "桩") } }) { @Suppress("UNCHECKED_CAST") val map = it as SparseArray<String>; for (i in 0 until count) if (map[i * 7 + 1000] != null) sink++ }
        log("$count 个，比完了")
    }
}
