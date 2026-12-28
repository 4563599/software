package com.demo.cases

import com.demo.*
import okhttp3.Cache
import okhttp3.CacheControl
import okhttp3.Interceptor
import okhttp3.OkHttpClient
import okhttp3.Request
import java.io.File
import java.net.HttpURLConnection
import java.net.URL
import java.util.concurrent.CountDownLatch

/**
 * A41 网络优化、OkHttp 拦截器、明文限制
 * 场景：打开首页要发好几个请求。服务器就开在这个 App 里，不用联网。
 */
class A41_Network : CasePage() {
    private val base = LocalServer.start()
    private fun get(client: OkHttpClient, path: String, change: Request.Builder.() -> Unit = {}) = client.newCall(Request.Builder().url(base + path).apply(change).build()).execute()
    private fun time(work: () -> Unit): Long { val start = System.nanoTime(); work(); return (System.nanoTime() - start) / 1_000_000 }

    override fun build() {
        title("1. 拦截器：一层套一层，像洋葱")
        buttons("发一个请求" to { work {
            val client = OkHttpClient.Builder()
                // 应用拦截器：最外层，只走一次
                // ① 最外层：加日志
                .addInterceptor(Interceptor { chain ->
                    log("→ 我加的日志拦截器：请求进来")
                    // ② 关键：交给下一层，停在这里等它回来
                    val response = chain.proceed(chain.request())
                    log("← 我加的日志拦截器：拿到 ${response.code}")
                    response
                })
                // ③ token 过期，自动换新的，再发一次
                .addInterceptor(Interceptor { chain ->
                    log("  → 换 token 拦截器")
                    val response = chain.proceed(chain.request().newBuilder().header("token", "old").build())
                    if (response.code != 401) return@Interceptor response
                    log("  ! 收到 401，去换一个新 token，再发一次")
                    // 关键：不要的响应要关掉
                    response.close()
                    chain.proceed(chain.request().newBuilder().header("token", "new").build())
                })
                // ④ 最里层：真的要发出去了
                .addNetworkInterceptor(Interceptor { chain -> log("    → 网络拦截器：真的要发出去了，token=${chain.request().header("token")}"); chain.proceed(chain.request()) }).build()
            // ⑤ 页面只写这一句，中间的事都不用管
            good("页面拿到：${get(client, "/order").use { it.body!!.string() }}，它不知道中间换过 token")
        } })
        text("OkHttp 自己也是用拦截器写的：重试 → 补请求头 → 缓存 → 建立连接 → 发送。这就是责任链模式。")

        title("2. 省时间的几种办法")
        val bars = bars()
        buttons("都测一遍" to { work {
            val client = OkHttpClient.Builder().cache(Cache(File(requireContext().cacheDir, "http"), 5L * 1048576)).build()
            client.cache!!.evictAll()
            fun put(name: String, value: Long, text: String, color: Int) = ui { bars.put(name, value.toDouble(), text, color) }

            val a = LocalServer.connections.get()
            // ⑥ 错：每次都重新建立连接
            val slow = time { repeat(10) { get(client, "/small") { header("Connection", "close") }.close() } }
            put("10 个请求，每次新建连接", slow, "$slow 毫秒，${LocalServer.connections.get() - a} 个连接", C.red)
            val b = LocalServer.connections.get()
            // ⑦ 对：一个 App 只用一个 OkHttpClient，连接才能复用（关键）
            val fast = time { repeat(10) { get(client, "/small").close() } }
            put("10 个请求，复用连接", fast, "$fast 毫秒，${LocalServer.connections.get() - b} 个连接", C.green)

            val one = time { repeat(3) { get(client, "/data").use { it.body!!.string() } } }
            put("3 个接口，一个接一个", one, "$one 毫秒", C.red)
            // ⑧ 三个接口一起发
            val together = time { val wait = CountDownLatch(3); repeat(3) { Thread { get(client, "/data").use { it.body!!.string() }; wait.countDown() }.start() }; wait.await() }
            put("3 个接口，一起发", together, "$together 毫秒", C.green)

            get(client, "/data?cache").use { it.body!!.string() }
            // ⑨ 第二次从缓存里拿
            val hit = time { get(client, "/data?cache").use { it.body!!.string(); log("第二次请求从缓存来的吗？${it.networkResponse == null}") } }
            put("有缓存时", hit, "$hit 毫秒", C.green)

            get(client, "/data") { header("Accept-Encoding", "identity"); cacheControl(CacheControl.FORCE_NETWORK) }.use { it.body!!.string() }
            val plain = LocalServer.lastBytes
            get(client, "/data").use { it.body!!.string() }
            log("同样的内容：不压缩 ${plain / 1024} KB，gzip 压缩后 ${LocalServer.lastBytes / 1024} KB（OkHttp 会自动解开）")
        } })
        text("这个小服务器在每次新建连接时等 50 毫秒，模拟真实网络握手的时间。")

        title("3. Android 9 起，默认不许用 http")
        buttons("用 http 访问外面的网址" to { work {
            // ⑩ 访问外面的 http：被系统拦下
            try { (URL("http://example.com/").openConnection() as HttpURLConnection).responseCode; good("可以") } catch (e: Exception) { bad("${e.message}\n        请求在手机里就被拦下了，没有发出去") }
        } }, "用 http 访问本机" to { work {
            // ⑪ 访问本机的 http：单独允许过。这是系统自带的写法，比 OkHttp 啰嗦，也没有拦截器
            val connection = URL("$base/small").openConnection() as HttpURLConnection
            connection.connectTimeout = 3000
            good("可以：${connection.inputStream.bufferedReader().readText()}（在 res/xml/network_security.xml 里单独允许了 127.0.0.1）")
        } })
        text("正确的办法是服务器换成 https。HttpClient 已经从 Android 6 里删掉了，现在用 HttpURLConnection 或者 OkHttp。")
    }
}
