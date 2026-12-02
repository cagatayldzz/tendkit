import {useState} from 'react'
import Link from '@docusaurus/Link'
import useBaseUrl from '@docusaurus/useBaseUrl'
import useDocusaurusContext from '@docusaurus/useDocusaurusContext'
import Layout from '@theme/Layout'
import AppIcon from '../../../tendkit-desktop/macos/icon.svg'
import styles from './index.module.css'

const previews = [
  {label: 'Tool catalog', image: 'tools', alt: 'The TendKit tool catalog with installed versions and available updates.'},
  {label: 'Settings', image: 'settings', alt: 'TendKit settings for terminal PATH, appearance, language, and tool scans.'}
]

const features = [
  {
    title: 'Manage developer tools',
    text: 'See what’s installed, check versions, and review install, update, or removal plans before applying them.',
    link: '/guide/tools'
  },
  {
    title: 'Understand your PATH',
    text: 'See which executable takes priority and find other versions of the same tool.',
    link: '/guide/environment'
  },
  {
    title: 'Find what’s using disk space',
    text: 'Browse large development folders and review supported cleanup candidates before moving them to Trash.',
    link: '/guide/disk'
  },
  {
    title: 'Configure TendKit',
    text: 'Choose an interface language or appearance, refresh tool information, and check for app updates.',
    link: '/guide/settings'
  }
]

export default function Home() {
  const {siteConfig: {title, tagline, customFields}} = useDocusaurusContext()
  const [preview, setPreview] = useState(previews[0])
  const [theme, setTheme] = useState('dark')
  const previewUrl = useBaseUrl(`images/${preview.image}-${theme}.svg`)

  return (
    <Layout title="Developer tools and disk usage" description={tagline}>
      <main className={styles.landing} aria-labelledby="landing-title">
        <section className={styles.hero}>
          <div className={styles.wrap}>
            <AppIcon className={styles.icon} width="88" height="88" aria-hidden="true" />
            <h1 id="landing-title">Keep your developer<br className={styles.heroBreak} /> tools <span>in order.</span></h1>
            <p className={styles.intro}>Manage tool versions, see what’s on your PATH, and find what’s filling your disk in a native desktop app.</p>
            <div className={styles.actions}>
              <Link className={`${styles.button} ${styles.primary}`} href={customFields.downloadUrl}>Download for macOS</Link>
              <Link className={`${styles.button} ${styles.secondary}`} to="/guide/">Read the guide</Link>
            </div>
            <p className={styles.requirements}>macOS 15 or later · Apple Silicon and Intel</p>

            <figure className={styles.showcase}>
              <div className={styles.previewBar}>
                <div className={styles.previewChoices} role="group" aria-label="App previews">
                  {previews.map((item) => (
                    <button key={item.label} type="button" aria-pressed={preview === item} onClick={() => setPreview(item)}>
                      {item.label}
                    </button>
                  ))}
                </div>
                <div className={styles.previewChoices} role="group" aria-label="Preview theme">
                  {['light', 'dark'].map((item) => (
                    <button key={item} type="button" aria-pressed={theme === item} onClick={() => setTheme(item)}>
                      {item === 'light' ? 'Light' : 'Dark'}
                    </button>
                  ))}
                </div>
              </div>
              <img src={previewUrl} alt={`${preview.alt} ${theme === 'light' ? 'Light' : 'Dark'} theme.`} width="1200" height="740" />
            </figure>
          </div>
        </section>

        <section className={`${styles.wrap} ${styles.details}`} aria-labelledby="features-title">
          <h2 id="features-title">What you can do with {title}</h2>
          <div className={styles.featureGrid}>
            {features.map((feature) => (
              <article key={feature.link} className={styles.feature}>
                <h3><Link to={feature.link}>{feature.title}</Link></h3>
                <p>{feature.text}</p>
              </article>
            ))}
          </div>
        </section>

        <section className={`${styles.wrap} ${styles.next}`} aria-labelledby="next-title">
          <h2 id="next-title">Build and contribute</h2>
          <p>Run TendKit from source or explore how the desktop app and its engine work together.</p>
          <div className={styles.actions}>
            <Link className={styles.button} to="/development/">Development guide</Link>
            <Link className={styles.button} href={customFields.architectureUrl}>Architecture</Link>
          </div>
        </section>
      </main>
    </Layout>
  )
}
