import "./Hero.css"

const cow = `
        (__)
        (oo)
  /------\\/
 / |    ||
*  /\\---/\\
   ~~   ~~
`

export function Hero() {
    return (
        <div className="hero">
            <p>{cow}</p>
            <h1>APT Repository Explorer</h1>
        </div>
    )
}
