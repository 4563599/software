package com.demo.cases

import android.content.Intent
import android.content.pm.PackageManager
import android.graphics.Color
import android.net.Uri
import android.os.Bundle
import android.view.Gravity
import androidx.appcompat.app.AppCompatActivity
import com.demo.*

/**
 * A05 IntentFilter 的匹配
 * 场景：扫码得到 demo://charger/123，要打开充电桩页面。
 * AndroidManifest.xml 里给 FilterTargetActivity 写了三组过滤条件，这里拿不同的 Intent 去试。
 */
class A05_IntentFilters : CasePage() {
    override fun build() {
        text("清单里写的：\n1. 动作 com.demo.CHARGE\n2. 网址 demo://charger/…\n3. 分享文字 SEND + text/plain")
        val wrongCategory = Intent("com.demo.CHARGE").addCategory("com.demo.VIP")
        val tests = listOf(
            "动作对" to Intent("com.demo.CHARGE"),
            "动作写错" to Intent("com.demo.CHARGING"),
            // 关键：Intent 带的每个类别，过滤条件里都得有
            "多带了一个类别" to wrongCategory,
            "网址对" to Intent(Intent.ACTION_VIEW, Uri.parse("demo://charger/123")),
            "网址的主机不对" to Intent(Intent.ACTION_VIEW, Uri.parse("demo://user/123")),
            "分享文字" to Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, "桩很好用"),
            "分享图片" to Intent(Intent.ACTION_SEND).setType("image/png"))
        // ① 点“逐个试一遍”：7 个 Intent 依次去匹配
        buttons("逐个试一遍" to { for ((name, intent) in tests) check(name, intent) },
            // ② 点这两个：真的打开匹配到的页面
            "真的打开网址" to { startActivity(tests[3].second) }, "真的分享文字" to { startActivity(tests[5].second.setPackage(requireContext().packageName)) })
        text("也可以在电脑上试，效果和扫码一样：\nadb shell am start -a android.intent.action.VIEW -d demo://charger/123")
        text("没有匹配的就直接 startActivity，会抛 ActivityNotFoundException，所以要先查一下或者 try-catch。")
    }

    private fun check(name: String, intent: Intent) {
        val found = requireContext().packageManager.queryIntentActivities(Intent(intent).setPackage(requireContext().packageName), PackageManager.MATCH_DEFAULT_ONLY)
        if (found.isEmpty()) bad("$name：没有匹配的") else good("$name：匹配到 ${found[0].activityInfo.name.substringAfterLast('.')}")
    }
}

/** 被 Intent 打开的页面，显示自己收到了什么 */
class FilterTargetActivity : AppCompatActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val text = "被打开了\n\n动作 ${intent.action ?: "没有"}\n网址 ${intent.data ?: "没有"}\n桩编号 ${intent.data?.lastPathSegment ?: "没有"}\n文字 ${intent.getStringExtra(Intent.EXTRA_TEXT) ?: "没有"}\n\n点一下关闭"
        setContentView(label(text, 18f).apply { gravity = Gravity.CENTER; setBackgroundColor(Color.WHITE); setOnClickListener { finish() } })
    }
}
