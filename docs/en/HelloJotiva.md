# HelloJotiva

> Two mountains. One waits for snow, the other for the wind to fall.

## One snowfall, two arrivals

```mermaid
flowchart LR
    A["Snow on the ridge"] --> B["Sunlit slope"]
    A --> C["Shaded slope"]
    B --> D["Afternoon thaw"]
    C --> E["Wait for spring"]
    D --> F["Mountain stream"]
    E --> F
    F --> G["Lake"]
```

Half the snow arrives by afternoon. The other half sleeps under pine needles all winter.

## Colors on the lake

One window below the snow line holds the last of the light.

| Hour | Color | Where it settles |
| :--- | :--- | :--- |
| First light | Pearl | Frost on the tips of pine needles |
| Sunrise | Pale gold | A fine line along the ridge |
| Dusk | Ultramarine | The seam between lake and sky |
| Midnight | Amber | Lamplight on a paper shade |

## Below the surface

Let the waterline be zero. The reflection runs as deep as the mountain rises.

```javascript
const ridge = [1, 4, 2, 7, 3, 5, 1]
const reflect = height => -height
const lake = ridge.map(reflect)
```

In still air, the mountain and its reflection cancel each other out.

$$
h_{\text{sky}} + h_{\text{lake}} = 0
$$

A fish swims by. The whole mountain trembles.

![A pale arc of cyan rising through deep blue like a ripple on water](assets/hello-jotiva/blueprint-color-field.webp)
