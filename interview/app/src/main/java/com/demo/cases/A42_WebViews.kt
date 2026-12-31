package com.demo.cases

import android.annotation.SuppressLint
import android.content.MutableContextWrapper
import android.webkit.JavascriptInterface
import android.webkit.JsPromptResult
import android.webkit.WebChromeClient
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebView
import android.webkit.WebViewClient
import com.demo.*
import java.io.ByteArrayInputStream

/**
 * A42 WebView 与 JS 互相调用、WebView 优化
 * 场景：活动页是网页写的，点“立即充电”要打开 App 的功能；App 登录后，也要告诉网页。
 */
class A42_WebViews : CasePage() {
    /** 网页能调用的方法，都放在这里 */
    inner class Bridge {
        // ① 关键：不加这个注解，网页调不到（Android 4.2 起，堵住了一个大漏洞）
        @JavascriptInterface
        // 可以直接返回；注意不在主线程
        fun charge(id: String): String { log("App 收到网页的调用：充电 $id 号桩，线程 ${Thread.currentThread().name}"); return "订单 8 已创建" }
    }

    @SuppressLint("SetJavaScriptEnabled")
    override fun build() {
        val start = System.nanoTime()
        val web = WebView(MutableContextWrapper(requireContext()))
        val first = (System.nanoTime() - start) / 1_000_000
        web.settings.javaScriptEnabled = true
        // ② 办法一：把 Bridge 交给网页，网页里叫它 app
        web.addJavascriptInterface(Bridge(), "app")
        web.webChromeClient = object : WebChromeClient() {
            override fun onJsPrompt(view: WebView, url: String, message: String, value: String?, result: JsPromptResult): Boolean {
                // ③ 办法三：借用网页的输入框，能同步返回
                log("App 收到 prompt：$message"); result.confirm("prompt 的回答"); return true
            }
        }
        web.webViewClient = object : WebViewClient() {
            override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest): Boolean {
                if (request.url.scheme != "myapp") return false
                // ④ 办法二：约定一种网址，拿不到返回值
                log("App 拦下网址：${request.url}"); return true
            }
            override fun shouldInterceptRequest(view: WebView, request: WebResourceRequest): WebResourceResponse? {
                if (!request.url.path.orEmpty().endsWith("/big.js")) return null
                // ⑤ 关键：网页要的文件，直接给 App 里带的，离线包就是这么做的
                log("网页要 big.js，直接用 App 里带的，不去网上下载")
                return WebResourceResponse("application/javascript", "utf-8", ByteArrayInputStream("window.fromApp='来自 App 里的文件'".toByteArray()))
            }
        }
        web.loadDataWithBaseURL("https://local.test/", PAGE, "text/html", "utf-8", null)
        add(web, 210)
        // 关键：先拿下来再销毁，不然会泄漏
        onClose { (web.parent as? android.view.ViewGroup)?.removeView(web); web.destroy() }

        title("App 调网页")
        // ⑥ App 调网页：能拿到返回值
        buttons("evaluateJavascript" to { web.evaluateJavascript("show('App 说：已登录，用户小明')") { log("网页返回：$it") } },
            // ⑦ 老办法：拿不到返回值
            "loadUrl(\"javascript:\")" to { web.loadUrl("javascript:void show('App 用老办法说的')"); log("老办法，拿不到返回值。而且前面要写 void，不然返回值会把整个网页换掉") })
        title("优化：WebView 创建很慢")
        buttons("再创建一个，比一比" to {
            val again = System.nanoTime()
            // ⑧ 第二次创建就快多了
            WebView(requireContext()).destroy()
            log("第一次创建 $first 毫秒，第二次 ${(System.nanoTime() - again) / 1_000_000} 毫秒")
            log("第一次要启动浏览器内核。所以可以在 App 空闲时先创建好一个，要用时直接拿")
        })
        text("第一次的时间，只有杀掉 App 重新打开这个案例才准。其他优化：离线包、接口和页面同时请求、公用模板先加载好。")
    }

    companion object {
        private const val PAGE = """<meta name=viewport content="width=device-width"><style>body{font:15px sans-serif;margin:12px}button{font-size:14px;margin:4px 4px 4px 0;padding:8px}#t{color:#15803d;margin-top:8px}</style>
<script src="big.js"></script><b>这是网页</b><br>
<button onclick="show(app.charge('12'))">注入对象</button><button onclick="location.href='myapp://charge?id=12'">拦截网址</button><button onclick="show(prompt('充电 12'))">prompt</button><button onclick="show(window.fromApp)">big.js 哪来的</button>
<div id=t>网页的结果显示在这里</div><script>function show(x){document.getElementById('t').innerText=x;return '网页收到了'}</script>"""
    }
}
