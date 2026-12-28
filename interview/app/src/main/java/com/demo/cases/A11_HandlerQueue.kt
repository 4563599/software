package com.demo.cases

import android.os.Handler
import android.os.Looper
import android.os.Message
import android.os.SystemClock
import com.demo.*

/**
 * A11 Handler 消息机制
 * 场景：像银行排队。Handler 负责取号，MessageQueue 是队伍，Looper 是柜员，一个个叫号。
 */
class A11_HandlerQueue : CasePage() {
    private val handler = object : Handler(Looper.getMainLooper()) {
        override fun handleMessage(message: Message) = log("    handleMessage 收到 what=${message.what}，obj=${message.obj}")
    }

    override fun build() {
        onClose { handler.removeCallbacksAndMessages(null) }
        title("1. 按时间排队，不是按发送的先后")
        // ① 先发的要等 300 毫秒，最后发的马上
        buttons("发 3 条" to {
            log("依次发出：300 毫秒后、100 毫秒后、马上")
            handler.postDelayed({ log("    300 毫秒的") }, 300)
            handler.postDelayed({ log("    100 毫秒的") }, 100)
            handler.post { log("    马上的，但也要等现在这段代码做完") }
            log("发送的方法已经结束")
        })

        title("2. post 和 sendMessage")
        // ② 两种发法各来一条
        buttons("各发一条" to {
            handler.post { log("    post 的代码直接执行，不经过 handleMessage") }
            // 关键：obtain 会重复用旧的 Message，不用每次 new
            handler.sendMessage(Message.obtain(handler, 7, "你好"))
            val message = Message.obtain(handler) { }
            log("post 其实就是把代码放进 Message.callback：${message.callback != null}")
        })
        text("一段代码只用一次，用 post；同一类事反复来、要按类型分别处理，用 sendMessage。")

        title("3. Looper 是死循环，为什么不卡")
        // ③ 主线程空等 2 秒，量一量用了多少 CPU
        buttons("空等 2 秒，看用了多少 CPU" to {
            val wall = SystemClock.uptimeMillis(); val cpu = SystemClock.currentThreadTimeMillis()
            handler.postDelayed({
                log("过了 ${SystemClock.uptimeMillis() - wall} 毫秒，主线程只用了 ${SystemClock.currentThreadTimeMillis() - cpu} 毫秒 CPU")
                good("没有消息时它在睡觉（nativePollOnce），有消息才被叫醒")
            }, 2000)
        // ④ 一条消息故意做 1.5 秒
        }, "真正会卡的是这个" to {
            log("现在有一条消息要做 1.5 秒，后面的都得等")
            val at = now()
            handler.post { log("    后面的消息等了 ${now() - at} 毫秒") }
            // 坏：一条消息做太久，后面的点击、刷新全在排队
            Thread.sleep(1500)
        })

        title("4. 主线程空闲时再做")
        // ⑤ 等主线程没事了再做
        buttons("IdleHandler" to {
            // 返回 false：只做一次
            Looper.myQueue().addIdleHandler { log("    空闲了才轮到我"); false }
            repeat(3) { handler.post { log("    普通消息 ${it + 1}") } }
        })
    }
}
