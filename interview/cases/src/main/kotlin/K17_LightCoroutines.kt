package com.demo.k17

import kotlin.coroutines.*
import kotlinx.coroutines.*
import java.util.concurrent.atomic.AtomicInteger

/**
 * K17 为什么协程比线程轻量
 * 场景：同时有 1 万个设备在等回复。
 * 看什么：1 万个协程只多用十来个线程；1000 个任务各开一个线程，就要 1000 个；再看协程怎么“记住做到哪一步”。
 */
fun threads() = Thread.getAllStackTraces().size

fun main() {
    val before = threads()
    println("== 1 万个协程，每个等 1 秒 ==")
    val done = AtomicInteger()
    var most = 0
    var start = System.currentTimeMillis()
    runBlocking(Dispatchers.Default) {
        repeat(10_000) { launch { delay(1000); done.incrementAndGet() } }
        delay(500)
        most = threads() - before
    }
    println("  完成 ${done.get()} 个，${System.currentTimeMillis() - start} 毫秒，多用了 $most 个线程")

    println("\n== 1000 个线程，每个等 1 秒 ==")
    start = System.currentTimeMillis(); val ready = java.util.concurrent.CountDownLatch(1)
    val list = List(1000) { Thread { ready.await(); Thread.sleep(1000) }.apply { start() } }      // 全部开好了，再一起等 1 秒
    most = threads() - before; ready.countDown()
    list.forEach { it.join() }
    println("  ${System.currentTimeMillis() - start} 毫秒，多用了 $most 个线程。每个线程光是栈就要预留约 1MB 地址")

    println("\n== 在协程里写 Thread.sleep，就没有好处了 ==")
    runBlocking {
        start = System.currentTimeMillis()
        val a = launch { delay(200) }; val b = launch { delay(200) }; a.join(); b.join()
        println("  两个 delay(200)：       ${System.currentTimeMillis() - start} 毫秒，等的时候让出了线程")
        start = System.currentTimeMillis()
        val c = launch { Thread.sleep(200) }; val d = launch { Thread.sleep(200) }; c.join(); d.join()
        println("  两个 Thread.sleep(200)：${System.currentTimeMillis() - start} 毫秒，占着线程不放，只能排队")
    }

    println("\n== 自己动手：暂停和继续是什么 ==")
    var saved: Continuation<String>? = null                          // “从哪里接着做”就存在这个对象里
    val work: suspend () -> Unit = {
        println("    第 1 段：发出请求")
        val answer = suspendCoroutine<String> { saved = it }          // 关键：记下位置，然后直接返回，不占线程
        println("    第 2 段：收到 $answer")
    }
    work.startCoroutine(Continuation(EmptyCoroutineContext) { println("    全部做完") })
    println("  startCoroutine 已经返回了，但第 2 段还没做。现在主线程可以干别的")
    saved!!.resume("设备回复")                                         // 关键：结果来了，从刚才的地方接着做
    println("  保存位置的对象是一个普通的类：${saved!!::class.java.simpleName}")
}
