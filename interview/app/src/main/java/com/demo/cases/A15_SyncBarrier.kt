package com.demo.cases

import android.os.Build
import android.os.Handler
import android.os.Looper
import com.demo.*

/**
 * A15 同步屏障
 * 场景：要刷新界面时，队伍里前面还有很多普通消息，刷新得能插队，不然就会掉帧。
 */
class A15_SyncBarrier : CasePage() {
    override fun build() {
        if (Build.VERSION.SDK_INT < 28) { text("这个案例要 Android 9 以上"); return }
        val normal = Handler(Looper.getMainLooper())
        // 关键：它发的都是“异步消息”，屏障拦不住
        val urgent = Handler.createAsync(Looper.getMainLooper())
        val box = add(requireContext().box("被刷新的 View", C.blue), 48)
        // 先记下来，最后一起显示：改界面上的字也会请求刷新，会有屏障
        val order = ArrayList<String>()

        fun send() {
            order.clear()
            // 先发的
            // ① 先发 3 条普通的
            for (i in 1..3) normal.post { order += "普通消息 $i" }
            // 后发的
            // ② 最后才发 1 条异步的
            urgent.post { order += "异步消息（最后发的）" }
            normal.postDelayed({ order.forEachIndexed { i, name -> log("    第 ${i + 1} 个执行：$name") } }, 200)
        }

        title("没有屏障：谁先来谁先做")
        buttons("先发 3 条普通的，再发 1 条异步的" to {
            clearLog()
            log("没有屏障")
            // 等界面安静下来，这时队伍里没有屏障
            // ③ 点第一个按钮：没有屏障，按先后来
            normal.postDelayed({ send() }, 300)
        })

        title("有屏障：异步的插队")
        buttons("先请求刷新，再发同样的消息" to {
            clearLog()
            log("requestLayout：系统会往队伍里放一个屏障")
            normal.postDelayed({
                // 关键：ViewRootImpl.scheduleTraversals 会放屏障，等画完再拿掉
                // ④ 点第二个按钮：先请求刷新，这时系统会放屏障
                box.requestLayout()
                send()
            }, 300)
        })
        text("屏障像一个挡板：普通消息全被挡住，只放异步消息过去。系统用它保证“画界面”最先做，画完马上把挡板拿掉。\n\n放屏障的方法 postSyncBarrier 不对外开放：如果忘了拿掉，普通消息就永远不执行，整个 App 像死机一样。")
    }
}
