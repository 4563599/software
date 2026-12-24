package com.demo.k16

import kotlinx.coroutines.*

/**
 * K16 协程
 * 场景：打开页面，先登录，再同时拿订单和优惠券。
 * 看什么：等待时线程没有闲着；同时请求省一半时间；一个失败或页面关闭，其余的自动取消。
 */
val start = System.currentTimeMillis()
fun say(text: String) = println("  %5d 毫秒  %-8s %s".format(System.currentTimeMillis() - start, Thread.currentThread().name.substringBefore(" @").substringBefore("-worker"), text))

suspend fun login(): String { delay(200); return "小明" }           // delay 是挂起：让出线程，200 毫秒后回来
suspend fun orders(user: String): Int { delay(300); return 3 }
suspend fun coupons(user: String): Int { delay(300); return 5 }

/** 用回调写，一层套一层 */
fun callbackStyle(done: () -> Unit) {
    fun later(ms: Long, next: () -> Unit) = Thread { Thread.sleep(ms); next() }.start()
    later(200) { later(300) { later(300) { say("回调写法：拿到了，嵌套了 3 层，还没有处理失败"); done() } } }
}

fun main() = runBlocking<Unit> {
    val finished = CompletableDeferred<Unit>()
    callbackStyle { finished.complete(Unit) }
    finished.await()

    println("\n== 一个个来 ==")
    say("开始")
    val user = login()                                              // 看起来像普通代码，其实没有卡住线程
    say("${user}有 ${orders(user)} 个订单，${coupons(user)} 张券，两个 300 是相加的")

    println("\n== 同时发 ==")
    say("开始")
    val a = async { orders(user) }                                  // 关键：async 马上开始，不等它
    val b = async { coupons(user) }
    say("${a.await()} 个订单，${b.await()} 张券，总时间只有 300")

    println("\n== 等待的时候，同一个线程可以干别的 ==")
    val waiting = launch { say("甲：开始等 200 毫秒"); delay(200); say("甲：等完了") }
    launch { delay(50); say("乙：趁甲在等，我先做") }
    waiting.join()

    println("\n== 切换线程 ==")
    say("在主线程")
    withContext(Dispatchers.IO) { say("耗时的事放到 IO 线程") }        // 关键：suspend 不会自动切线程，要自己写
    say("自动回到主线程")

    println("\n== 页面关了，里面的全部取消 ==")
    val page = CoroutineScope(Dispatchers.Default)
    repeat(3) { i -> page.launch { try { delay(5000); say("不会执行到这里") } catch (e: CancellationException) { say("请求 $i 被取消"); throw e } } }
    delay(50)
    page.cancel()                                                   // lifecycleScope、viewModelScope 会自动做这件事
    delay(50)

    println("\n== 一个失败，兄弟也停下 ==")
    try {
        coroutineScope {
            launch { try { delay(5000) } finally { say("券：还没做完就被停掉") } }
            launch { delay(50); throw IllegalStateException("订单接口挂了") }
        }
    } catch (e: IllegalStateException) { say("统一在外面处理：${e.message}") }
}
