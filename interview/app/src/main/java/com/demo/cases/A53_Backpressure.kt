package com.demo.cases

import com.demo.*
import io.reactivex.rxjava3.core.BackpressureStrategy
import io.reactivex.rxjava3.core.Flowable
import io.reactivex.rxjava3.core.Observable
import io.reactivex.rxjava3.disposables.CompositeDisposable
import io.reactivex.rxjava3.plugins.RxJavaPlugins
import io.reactivex.rxjava3.schedulers.Schedulers
import org.reactivestreams.Subscriber
import org.reactivestreams.Subscription
import java.util.concurrent.atomic.AtomicInteger

/**
 * A53 RxJava 背压
 * 场景：设备每毫秒发来一个数据，界面 20 毫秒才能处理一个。多出来的怎么办？
 */
class A53_Backpressure : CasePage() {
    private val running = CompositeDisposable()

    override fun build() {
        // 关键：页面关了要取消，不然会泄漏
        onClose { running.dispose() }
        // 关键：取消时，正在干活的线程会被打断而抛异常，这时已经没人接了。不写这句，App 会直接崩
        RxJavaPlugins.setErrorHandler { }
        val bars = bars()

        title("生产 1000 个，每个要处理 20 毫秒，看 1 秒之后")
        buttons("Observable：不管" to {
            running.clear()
            val made = AtomicInteger(); val used = AtomicInteger()
            // ① 不管下游忙不忙，一直发，全堆在内存里
            running.add(Observable.create<Int> { out -> for (i in 1..1000) { if (out.isDisposed) break; made.incrementAndGet(); out.onNext(i); Thread.sleep(1) } }
                .subscribeOn(Schedulers.io()).observeOn(Schedulers.computation()).subscribe({ Thread.sleep(20); used.incrementAndGet() }, {}))
            main.postDelayed({ val left = made.get() - used.get(); bars.put("Observable 积压", left.toDouble(), "$left 个", C.red); bad("生产了 ${made.get()}，处理了 ${used.get()}，积压 $left 个，全在内存里，越来越多") }, 1000)
        }, "BUFFER" to { flow("BUFFER", BackpressureStrategy.BUFFER, bars) }, "DROP" to { flow("DROP", BackpressureStrategy.DROP, bars) },
            // ② 四种办法都走下面的 flow()
            "LATEST" to { flow("LATEST", BackpressureStrategy.LATEST, bars) }, "ERROR" to { flow("ERROR", BackpressureStrategy.ERROR, bars) })
        text("BUFFER：全留着，内存会涨\nDROP：处理不过来的，新来的直接扔\nLATEST：也是扔，但总留着最新的一个（适合显示实时功率）\nERROR：满了就报错 MissingBackpressureException")

        title("背压的本质：下游说要几个，上游才给几个")
        buttons("一次要 2 个" to {
            Flowable.range(1, 6).doOnRequest { log("    上游听到：要 $it 个") }.subscribe(object : Subscriber<Int> {
                private lateinit var link: Subscription
                // ③ 关键：request(n) 就是“我还能处理 n 个”
                override fun onSubscribe(s: Subscription) { link = s; s.request(2) }
                // ④ 处理完 2 个，再要 2 个
                override fun onNext(value: Int) { log("收到 $value"); if (value % 2 == 0) link.request(2) }
                override fun onError(e: Throwable) {}
                override fun onComplete() { good("全部收完") }
            })
        })
        text("Kotlin 的 Flow 天生就有背压：下游没处理完，上游的 emit 会挂起等着；要丢就写 buffer(DROP_OLDEST) 或者 conflate()。")
    }

    private fun flow(name: String, how: BackpressureStrategy, bars: Bars) {
        running.clear()
        val made = AtomicInteger(); val got = java.util.Collections.synchronizedList(ArrayList<Int>()); var error = ""
        running.add(Flowable.create<Int>({ out -> for (i in 1..1000) { if (out.isCancelled) break; made.incrementAndGet(); out.onNext(i); Thread.sleep(1) } }, how)
            // 8：中间最多放 8 个（默认 128）
            .subscribeOn(Schedulers.io()).observeOn(Schedulers.computation(), false, 8)
            .subscribe({ Thread.sleep(20); got += it }, { error = it.javaClass.simpleName }))
        main.postDelayed({
            val last = got.lastOrNull() ?: 0
            val left = if (how == BackpressureStrategy.BUFFER) made.get() - got.size else minOf(8, made.get() - got.size)
            bars.put("$name 积压", left.toDouble(), if (error.isEmpty()) "$left 个" else "报错了", if (error.isEmpty() && left < 50) C.green else C.red)
            log("$name：生产了 ${made.get()}，处理了 ${got.size}，最后处理的是第 $last 个" + (if (error.isEmpty()) "" else "，$error") + "\n        处理过的：${got.takeLast(12)}")
        }, 1000)
    }
}
