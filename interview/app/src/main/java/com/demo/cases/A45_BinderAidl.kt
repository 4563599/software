package com.demo.cases

import android.app.Service
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.ServiceConnection
import android.os.*
import com.demo.*

/**
 * A45 Binder、AIDL、Messenger
 * 场景：充电服务跑在另一个进程里（它崩了不会带着界面一起崩），界面要让它干活，还要听它报进度。
 */
class A45_BinderAidl : CasePage() {
    private var charger: ICharger? = null
    private var messenger: Messenger? = null

    private val connection = object : ServiceConnection {
        override fun onServiceConnected(name: ComponentName, binder: IBinder) {
            // ① 关键：同一个进程就直接用；不同进程会包成代理（Proxy）
            charger = ICharger.Stub.asInterface(binder)
            log("连上了，拿到的是 ${binder.javaClass.simpleName}，所以要跨进程")
            // ② 关键：对方死了要知道
            binder.linkToDeath({ charger = null; bad("对方进程没了！（linkToDeath 通知我的）") }, 0)
        }
        override fun onServiceDisconnected(name: ComponentName) { log("onServiceDisconnected，等系统把它重新拉起来") }
    }
    private val second = object : ServiceConnection { override fun onServiceConnected(name: ComponentName, binder: IBinder) { messenger = Messenger(binder) }; override fun onServiceDisconnected(name: ComponentName) { messenger = null } }

    override fun build() {
        val context = requireContext()
        context.bindService(Intent(context, ChargerService::class.java), connection, Context.BIND_AUTO_CREATE)
        context.bindService(Intent(context, MailService::class.java), second, Context.BIND_AUTO_CREATE)
        onClose { context.unbindService(connection); context.unbindService(second) }

        title("AIDL")
        val bars = bars()
        // ③ 看起来像调自己的方法，其实在另一个进程里执行
        buttons("你是谁" to { use { log("我是进程 ${Process.myPid()}，它说：${it.whoAreYou()}") } },
            "比一比快慢" to { use {
                val local = object : ICharger.Stub() { override fun add(a: Int, b: Int) = a + b; override fun whoAreYou() = ""; override fun start(listener: IProgress?) {}; override fun size(data: ByteArray?) = 0 }
                var sum = 0
                fun each(target: ICharger): Double { repeat(200) { i -> sum += target.add(i, 1) }; val start = System.nanoTime(); repeat(1000) { i -> sum += target.add(i, 1) }; return (System.nanoTime() - start) / 1e6 }
                // ④ 各调很多次，算一次要多久
                val near = each(local); val far = each(it)
                bars.put("同一个进程，直接调", near, "%.2f 微秒一次".format(near), C.green); bars.put("另一个进程，Binder", far, "%.1f 微秒一次".format(far), C.orange)
                log("Binder 数据只复制一次：从发送方复制到内核，内核和接收方共用同一块内存（mmap）")
            } },
            // ⑤ 关键：回调在 Binder 线程，改界面要切回主线程
            "开始充电，听进度" to { use { it.start(object : IProgress.Stub() { override fun onProgress(percent: Int) { good("进度 $percent%，在 ${Thread.currentThread().name} 线程收到") } }); log("start 马上就返回了") } },
            // ⑥ 超过 1 MB，传不过去
            "传 2MB 过去" to { use { try { log("它收到 ${it.size(ByteArray(2 * 1048576))} 字节") } catch (e: RemoteException) { bad("${e.javaClass.simpleName}：一次最多约 1MB，大文件用共享内存或者传文件描述符") } } },
            // ⑦ 对方崩了，自己没事
            "让它崩掉" to { use { try { it.add(-1, -1) } catch (e: RemoteException) { bad("调用时抛了 ${e.javaClass.simpleName}，我自己没事") } } })

        title("Messenger：不用写 AIDL，一条条排队处理")
        // ⑧ Messenger：把要说的装进 Message
        buttons("发消息" to { messenger?.send(Message.obtain(null, 1).apply { data = Bundle().apply { putString("text", "你好") }; replyTo = Messenger(Handler(Looper.getMainLooper()) { log("收到回信：${it.data.getString("text")}"); true }) }) ?: bad("还没连上") })
        text("怎么选：只在自己 App 里传，用 Messenger 最简单；要同时处理很多调用、要返回值，用 AIDL；传数据表，用 ContentProvider（案例 A07）；广播、Intent 传小东西；大文件用共享内存；还有 Socket、管道。它们大多数的底层都是 Binder。")
    }

    private fun use(work: (ICharger) -> Unit) { val target = charger ?: return bad("还没连上，再点一次"); try { work(target) } catch (e: DeadObjectException) { bad("它已经不在了：DeadObjectException") } }
}

/** 在清单里写了 android:process=":remote" */
class ChargerService : Service() {
    private val door = object : ICharger.Stub() {
        override fun add(a: Int, b: Int): Int { if (a == -1) Process.killProcess(Process.myPid()); return a + b }
        // 关键：在 Binder 线程池里执行，可能同时来好几个，要注意线程安全
        override fun whoAreYou() = "进程 ${Process.myPid()}，线程 ${Thread.currentThread().name}"
        override fun start(listener: IProgress) { Thread { for (i in 1..4) { Thread.sleep(200); try { listener.onProgress(i * 25) } catch (_: RemoteException) { return@Thread } } }.start() }
        override fun size(data: ByteArray) = data.size
    }
    override fun onBind(intent: Intent): IBinder = door
}

class MailService : Service() {
    private val messenger = Messenger(Handler(Looper.getMainLooper()) { message ->
        message.replyTo.send(Message.obtain().apply { data = Bundle().apply { putString("text", "进程 ${Process.myPid()} 收到了“${message.data.getString("text")}”") } })
        true
    })
    override fun onBind(intent: Intent): IBinder = messenger.binder
}
