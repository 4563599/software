package com.demo.cases

import android.os.Handler
import android.os.HandlerThread
import android.os.Looper
import com.demo.*

/**
 * A12 子线程里用 Handler、HandlerThread
 * 场景：蓝牙指令要在后台一条条发，不能同时发两条。
 */
class A12_ThreadLooper : CasePage() {
    override fun build() {
        title("1. 子线程里直接 new Handler")
        // ① 错：子线程没有 Looper，直接报错
        buttons("不准备 Looper" to {
            Thread {
                try { @Suppress("DEPRECATION") Handler(); good("成功") } catch (e: RuntimeException) { bad("${e.javaClass.simpleName}：${e.message?.take(120)}") }
            }.start()
        // ② 对：先准备好 Looper，再创建 Handler
        }, "先准备 Looper" to {
            Thread {
                // 关键 1：给这个线程配一个 Looper（存在 ThreadLocal 里）
                Looper.prepare()
                val handler = Handler(Looper.myLooper()!!)
                handler.post { good("在 ${Thread.currentThread().name} 里收到了消息") }
                handler.postDelayed({ log("    quit，线程结束"); Looper.myLooper()!!.quit() }, 100)
                // 关键 2：开始循环取消息，不 quit 就一直停在这里
                Looper.loop()
                log("    loop 后面的代码，quit 之后才执行")
            }.start()
        // ③ 只是想回主线程：用主线程的 Looper
        }, "用主线程的 Looper" to {
            Thread { Handler(Looper.getMainLooper()).post { good("消息跑到了 ${Thread.currentThread().name} 线程") } }.start()
        })
        text("主线程不用自己准备，因为系统在 ActivityThread.main() 里已经准备好了。")

        title("2. HandlerThread：自带 Looper 的线程")
        // ④ 4 条指令交给同一个线程，按顺序做
        buttons("发 4 条蓝牙指令" to {
            val worker = HandlerThread("蓝牙线程").apply { start() }
            val handler = Handler(worker.looper)
            for (i in 1..4) handler.post {
                log("    指令 $i 开始（${Thread.currentThread().name}）")
                Thread.sleep(150)
                log("    指令 $i 完成")
            }
            // 关键：做完手里的再结束；quit() 是马上结束，后面的不做了
            worker.quitSafely()
            log("4 条都交出去了，主线程没有卡")
        // ⑤ 每条开一个线程：同时开始，顺序乱
        }, "每条开一个线程" to {
            for (i in 1..4) Thread { log("    指令 $i 开始（${Thread.currentThread().name}）"); Thread.sleep(150); log("    指令 $i 完成") }.start()
        // ⑥ 两种结束的办法
        }, "quit 和 quitSafely" to {
            for (safe in listOf(true, false)) {
                val worker = HandlerThread("t").apply { start() }
                var done = 0
                val handler = Handler(worker.looper)
                repeat(5) { handler.post { Thread.sleep(20); done++ } }
                Thread.sleep(30)
                if (safe) worker.quitSafely() else worker.quit()
                worker.join()
                log("${if (safe) "quitSafely" else "quit      "}：5 个任务做了 $done 个")
            }
        })
        text("HandlerThread 只有一个线程，按顺序做；每条开一个线程，会同时开始，顺序也乱。")
    }
}
