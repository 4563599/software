// A45：两个进程都按这份约定来说话。编译后会生成 ICharger.java，里面的 Stub 是服务端，Proxy 是客户端
package com.demo.cases;

import com.demo.cases.IProgress;

interface ICharger {
    int add(int a, int b);
    String whoAreYou();
    void start(in IProgress listener);
    int size(in byte[] data);
}
