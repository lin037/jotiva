# HelloJotiva

> 山有两座。一座等雪，另一座等风停。

## 一场雪，两次抵达

```mermaid
flowchart LR
    A["山脊落雪"] --> B["向阳坡"]
    A --> C["背阴坡"]
    B --> D["午后融化"]
    C --> E["等到春天"]
    D --> F["汇入山溪"]
    E --> F
    F --> G["湖心"]
```

向阳的一半，午后就到了。背阴的一半，在松针下多睡了一个冬天。

## 湖上的颜色

天色一点点暗下去。最后亮着的，是雪线以下的一扇窗。

| 时分 | 颜色 | 落在何处 |
| :--- | :--- | :--- |
| 破晓 | 月白 | 松针尖上的霜 |
| 日出 | 浅金 | 山脊薄薄的一线 |
| 入暮 | 群青 | 水天相接的地方 |
| 夜深 | 琥珀 | 窗纸上的灯火 |

## 水面以下

把水面记作零。山有多高，倒影就有多深。

```javascript
const ridge = [1, 4, 2, 7, 3, 5, 1]
const reflect = height => -height
const lake = ridge.map(reflect)
```

风还没来，山和它的倒影恰好相抵。

$$
h_{\text{sky}} + h_{\text{lake}} = 0
$$

一尾鱼游过，整座山轻轻晃了一下。

![一弯浅青从深蓝中浮起，像风掠过水面](assets/hello-jotiva/blueprint-color-field.webp)
